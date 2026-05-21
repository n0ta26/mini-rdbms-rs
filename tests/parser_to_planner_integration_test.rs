use mini_rdbms_rs::access::RecordId;
use mini_rdbms_rs::cli::executor::ExecutionPlan;
use mini_rdbms_rs::cli::optimizer::RuleBasedOptimizer;
use mini_rdbms_rs::cli::parser::{Parser, SubsetSqlParser};
use mini_rdbms_rs::cli::planner::{Planner, QueryPlanner};

#[test]
fn parse_insert_and_build_execution_plan() {
    let parser = SubsetSqlParser::new();
    let planner = QueryPlanner::new(RuleBasedOptimizer);

    let statement = parser
        .parse("INSERT VALUES ('hello')")
        .expect("failed to parse insert");
    let plan = planner.plan(statement).expect("failed to plan insert");

    assert_eq!(
        plan,
        ExecutionPlan::Insert {
            record: b"hello".to_vec(),
        }
    );
}

#[test]
fn parse_select_and_build_execution_plan() {
    let parser = SubsetSqlParser::new();
    let planner = QueryPlanner::new(RuleBasedOptimizer);

    let statement = parser
        .parse("SELECT WHERE RECORD_ID = (4, 2);")
        .expect("failed to parse select");
    let plan = planner.plan(statement).expect("failed to plan select");

    assert_eq!(
        plan,
        ExecutionPlan::SelectById {
            record_id: RecordId::new(4, 2),
        }
    );
}

#[test]
fn parse_delete_and_build_execution_plan() {
    let parser = SubsetSqlParser::new();
    let planner = QueryPlanner::new(RuleBasedOptimizer);

    let statement = parser
        .parse("DELETE WHERE RECORD_ID = (9, 1)")
        .expect("failed to parse delete");
    let plan = planner.plan(statement).expect("failed to plan delete");

    assert_eq!(
        plan,
        ExecutionPlan::DeleteById {
            record_id: RecordId::new(9, 1),
        }
    );
}
