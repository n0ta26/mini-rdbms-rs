use crate::catalog::{Catalog, ColumnSchema, ColumnType, TableId, TableSchema, Value};
use crate::cli::binder::Binder;
use crate::cli::executor::{EqualityFilter, ExecutionPlan};
use crate::cli::optimizer::{Optimizer, RuleBasedOptimizer};
use crate::cli::parser::{ColumnDefinitionAst, LiteralAst, Statement};
use crate::cli::planner::{
    LogicalExpression, LogicalPlan, LogicalPlanner, Planner, PlannerError, PlannerResult,
    QueryPlanner, TypeChecker,
};

pub trait CatalogPlanner {
    fn plan(&self, statement: Statement, catalog: &Catalog) -> PlannerResult<ExecutionPlan>;
}

#[derive(Debug, Clone, Default)]
pub struct RelationQueryPlanner<O = RuleBasedOptimizer> {
    optimizer: O,
}

impl<O> RelationQueryPlanner<O> {
    pub fn new(optimizer: O) -> Self {
        Self { optimizer }
    }
}

impl<O> CatalogPlanner for RelationQueryPlanner<O>
where
    O: Optimizer + Clone,
{
    fn plan(&self, statement: Statement, catalog: &Catalog) -> PlannerResult<ExecutionPlan> {
        if matches!(
            statement,
            Statement::Insert(_) | Statement::Select(_) | Statement::Delete(_)
        ) {
            return QueryPlanner::new(self.optimizer.clone()).plan(statement);
        }

        let bound = Binder::new(catalog).bind(statement)?;
        let checked = TypeChecker::new().check(bound)?;
        let logical_plan = LogicalPlanner::new().plan(checked)?;
        let optimized_plan = self.optimizer.optimize(logical_plan);

        lower_plan(optimized_plan, catalog)
    }
}

fn lower_plan(plan: LogicalPlan, catalog: &Catalog) -> PlannerResult<ExecutionPlan> {
    match plan {
        LogicalPlan::CreateTable {
            table_name,
            columns,
        } => Ok(ExecutionPlan::CreateTable {
            schema: build_schema(catalog, table_name, columns)?,
        }),
        LogicalPlan::InsertRow { table_id, values } => {
            let schema = table_schema(catalog, table_id)?;
            let values = values
                .into_iter()
                .map(|insert_value| lower_literal_expression(insert_value.value))
                .collect::<PlannerResult<Vec<_>>>()?;

            Ok(ExecutionPlan::InsertRow { schema, values })
        }
        LogicalPlan::Projection { input, expressions } => {
            let (table_id, filter) = lower_scan(*input)?;
            let schema = table_schema(catalog, table_id)?;
            let projection_column_ids = expressions
                .into_iter()
                .map(lower_column_expression)
                .collect::<PlannerResult<_>>()?;

            Ok(ExecutionPlan::SelectRows {
                schema,
                projection_column_ids,
                filter,
            })
        }
        LogicalPlan::DeleteByFilter {
            table_id,
            predicate,
        } => Ok(ExecutionPlan::DeleteMatchingRows {
            schema: table_schema(catalog, table_id)?,
            filter: lower_equality(predicate)?,
        }),
        other => Err(PlannerError::InvalidPlan {
            message: format!("unsupported table-oriented plan: {other:?}"),
        }),
    }
}

fn build_schema(
    catalog: &Catalog,
    table_name: String,
    definitions: Vec<ColumnDefinitionAst>,
) -> PlannerResult<TableSchema> {
    let next_table_id = catalog
        .tables()
        .iter()
        .map(|table| table.table_id().value())
        .max()
        .unwrap_or(0)
        .checked_add(1)
        .ok_or_else(|| PlannerError::InvalidSchema {
            message: "table identifier space is exhausted".to_owned(),
        })?;

    let columns = definitions
        .into_iter()
        .enumerate()
        .map(|(index, definition)| build_column(&table_name, index, definition))
        .collect::<PlannerResult<Vec<_>>>()?;

    TableSchema::new(TableId::new(next_table_id), table_name, columns).map_err(|error| {
        PlannerError::InvalidSchema {
            message: error.to_string(),
        }
    })
}

fn build_column(
    table_name: &str,
    index: usize,
    definition: ColumnDefinitionAst,
) -> PlannerResult<ColumnSchema> {
    let data_type = match definition.type_name.to_ascii_uppercase().as_str() {
        "INT64" => ColumnType::Int64,
        "BOOL" => ColumnType::Bool,
        "TEXT" => ColumnType::Text,
        "BYTES" => ColumnType::Bytes,
        _ => {
            return Err(PlannerError::UnsupportedColumnType {
                table_name: table_name.to_owned(),
                column_name: definition.name,
                type_name: definition.type_name,
            });
        }
    };

    let default_expr = definition
        .default_literal
        .as_ref()
        .map(|literal| {
            validate_and_format_default(table_name, &definition.name, data_type, literal)
        })
        .transpose()?;
    let column_id = u64::try_from(index)
        .ok()
        .and_then(|value| value.checked_add(1))
        .ok_or_else(|| PlannerError::InvalidSchema {
            message: "column identifier space is exhausted".to_owned(),
        })?;

    Ok(ColumnSchema::new(
        column_id,
        definition.name,
        data_type,
        definition.nullable,
        default_expr,
    ))
}

fn validate_and_format_default(
    table_name: &str,
    column_name: &str,
    data_type: ColumnType,
    literal: &LiteralAst,
) -> PlannerResult<String> {
    let value = literal_to_value(literal)?;

    if value.is_null() {
        return Ok("NULL".to_owned());
    }

    let actual = value
        .column_type()
        .expect("non-NULL values always have a column type");
    if actual != data_type {
        return Err(PlannerError::TypeMismatch {
            table_name: table_name.to_owned(),
            column_name: column_name.to_owned(),
            expected: data_type,
            actual,
        });
    }

    Ok(match value {
        Value::Int64(value) => value.to_string(),
        Value::Bool(true) => "TRUE".to_owned(),
        Value::Bool(false) => "FALSE".to_owned(),
        Value::Text(value) => format!("'{}'", value.replace('\'', "''")),
        Value::Null | Value::Bytes(_) => unreachable!("parser literals cannot produce bytes"),
    })
}

fn lower_scan(plan: LogicalPlan) -> PlannerResult<(TableId, Option<EqualityFilter>)> {
    match plan {
        LogicalPlan::SeqScan { table_id } => Ok((table_id, None)),
        LogicalPlan::Filter { input, predicate } => {
            let LogicalPlan::SeqScan { table_id } = *input else {
                return Err(PlannerError::InvalidPlan {
                    message: "filter input must be a sequential scan".to_owned(),
                });
            };

            Ok((table_id, Some(lower_equality(predicate)?)))
        }
        other => Err(PlannerError::InvalidPlan {
            message: format!("projection input must be a scan or filter, got {other:?}"),
        }),
    }
}

fn lower_equality(expression: LogicalExpression) -> PlannerResult<EqualityFilter> {
    let LogicalExpression::Equals { left, right } = expression else {
        return Err(PlannerError::InvalidPlan {
            message: "filter predicate must be equality".to_owned(),
        });
    };

    Ok(EqualityFilter {
        column_id: lower_column_expression(*left)?,
        value: lower_literal_expression(*right)?,
    })
}

fn lower_column_expression(expression: LogicalExpression) -> PlannerResult<u64> {
    match expression {
        LogicalExpression::Column(column) => Ok(column.column_id),
        other => Err(PlannerError::InvalidPlan {
            message: format!("expected a column expression, got {other:?}"),
        }),
    }
}

fn lower_literal_expression(expression: LogicalExpression) -> PlannerResult<Value> {
    match expression {
        LogicalExpression::Literal { value, .. } => literal_to_value(&value),
        other => Err(PlannerError::InvalidPlan {
            message: format!("expected a literal expression, got {other:?}"),
        }),
    }
}

fn literal_to_value(literal: &LiteralAst) -> PlannerResult<Value> {
    match literal {
        LiteralAst::Number(value) => i64::try_from(*value)
            .map(Value::Int64)
            .map_err(|_| PlannerError::IntegerOutOfRange { value: *value }),
        LiteralAst::String(value) => String::from_utf8(value.clone())
            .map(Value::Text)
            .map_err(|_| PlannerError::InvalidTextLiteral),
        LiteralAst::Boolean(value) => Ok(Value::Bool(*value)),
        LiteralAst::Null => Ok(Value::Null),
    }
}

fn table_schema(catalog: &Catalog, table_id: TableId) -> PlannerResult<TableSchema> {
    catalog
        .table_by_id(table_id)
        .cloned()
        .ok_or_else(|| PlannerError::InvalidPlan {
            message: format!("catalog does not contain table_id={}", table_id.value()),
        })
}
