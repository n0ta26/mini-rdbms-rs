use crate::cli::parser::{ParserError, ParserResult};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Symbol {
    LeftParen,
    RightParen,
    Comma,
    Equals,
    Semicolon,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum TokenKind {
    Word(String),
    Number(u64),
    StringLiteral(Vec<u8>),
    Symbol(Symbol),
    Eof,
}

impl TokenKind {
    pub(crate) fn as_display_text(&self) -> String {
        match self {
            TokenKind::Word(word) => word.clone(),
            TokenKind::Number(number) => number.to_string(),
            TokenKind::StringLiteral(_) => "string literal".to_string(),
            TokenKind::Symbol(symbol) => symbol.as_display_text().to_string(),
            TokenKind::Eof => "end of input".to_string(),
        }
    }
}

impl Symbol {
    pub(crate) fn as_display_text(self) -> &'static str {
        match self {
            Symbol::LeftParen => "(",
            Symbol::RightParen => ")",
            Symbol::Comma => ",",
            Symbol::Equals => "=",
            Symbol::Semicolon => ";",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Token {
    pub(crate) kind: TokenKind,
    pub(crate) position: usize,
}

impl Token {
    fn new(kind: TokenKind, position: usize) -> Self {
        Self { kind, position }
    }
}

#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Lexer;

impl Lexer {
    pub(crate) fn tokenize(input: &str) -> ParserResult<Vec<Token>> {
        let bytes = input.as_bytes();
        let mut tokens = Vec::new();
        let mut index = 0;

        while index < bytes.len() {
            let byte = bytes[index];

            if byte.is_ascii_whitespace() {
                index += 1;
                continue;
            }

            if is_identifier_start(byte) {
                let start = index;
                index += 1;

                while index < bytes.len() && is_identifier_continue(bytes[index]) {
                    index += 1;
                }

                let word = std::str::from_utf8(&bytes[start..index])
                    .expect("word token should always be valid UTF-8")
                    .to_string();
                tokens.push(Token::new(TokenKind::Word(word), start));
                continue;
            }

            if byte.is_ascii_digit() {
                let start = index;
                index += 1;

                while index < bytes.len() && bytes[index].is_ascii_digit() {
                    index += 1;
                }

                let literal = std::str::from_utf8(&bytes[start..index])
                    .expect("number token should always be valid UTF-8")
                    .to_string();
                let value = literal
                    .parse::<u64>()
                    .map_err(|_| ParserError::InvalidNumber {
                        position: start,
                        literal: literal.clone(),
                    })?;
                tokens.push(Token::new(TokenKind::Number(value), start));
                continue;
            }

            if byte == b'\'' {
                let start = index;
                index += 1;
                let mut literal = Vec::new();
                let mut terminated = false;

                while index < bytes.len() {
                    if bytes[index] == b'\'' {
                        if index + 1 < bytes.len() && bytes[index + 1] == b'\'' {
                            literal.push(b'\'');
                            index += 2;
                            continue;
                        }

                        index += 1;
                        terminated = true;
                        break;
                    }

                    literal.push(bytes[index]);
                    index += 1;
                }

                if !terminated {
                    return Err(ParserError::UnterminatedString { position: start });
                }

                tokens.push(Token::new(TokenKind::StringLiteral(literal), start));
                continue;
            }

            let symbol = match byte {
                b'(' => Symbol::LeftParen,
                b')' => Symbol::RightParen,
                b',' => Symbol::Comma,
                b'=' => Symbol::Equals,
                b';' => Symbol::Semicolon,
                _ => {
                    let token = char::from(byte).to_string();
                    return Err(ParserError::InvalidToken {
                        position: index,
                        token,
                    });
                }
            };

            tokens.push(Token::new(TokenKind::Symbol(symbol), index));
            index += 1;
        }

        tokens.push(Token::new(TokenKind::Eof, input.len()));
        Ok(tokens)
    }
}

fn is_identifier_start(byte: u8) -> bool {
    byte.is_ascii_alphabetic() || byte == b'_'
}

fn is_identifier_continue(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_'
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tokenize_basic_statement() {
        let tokens = Lexer::tokenize("SELECT WHERE RECORD_ID = (1, 2);").expect("tokenization");

        let kinds = tokens
            .into_iter()
            .map(|token| token.kind)
            .collect::<Vec<_>>();
        assert_eq!(
            kinds,
            vec![
                TokenKind::Word("SELECT".to_string()),
                TokenKind::Word("WHERE".to_string()),
                TokenKind::Word("RECORD_ID".to_string()),
                TokenKind::Symbol(Symbol::Equals),
                TokenKind::Symbol(Symbol::LeftParen),
                TokenKind::Number(1),
                TokenKind::Symbol(Symbol::Comma),
                TokenKind::Number(2),
                TokenKind::Symbol(Symbol::RightParen),
                TokenKind::Symbol(Symbol::Semicolon),
                TokenKind::Eof,
            ]
        );
    }

    #[test]
    fn tokenize_string_with_escaped_quote() {
        let tokens = Lexer::tokenize("INSERT VALUES ('O''Reilly')").expect("tokenization");

        assert!(matches!(
            tokens.get(3),
            Some(Token {
                kind: TokenKind::StringLiteral(value),
                ..
            }) if value == b"O'Reilly"
        ));
    }

    #[test]
    fn tokenize_returns_invalid_token_error() {
        let error = Lexer::tokenize("SELECT $").expect_err("should fail");

        assert_eq!(
            error,
            ParserError::InvalidToken {
                position: 7,
                token: "$".to_string(),
            }
        );
    }

    #[test]
    fn tokenize_returns_unterminated_string_error() {
        let error = Lexer::tokenize("INSERT VALUES ('abc)").expect_err("should fail");

        assert_eq!(error, ParserError::UnterminatedString { position: 15 });
    }
}
