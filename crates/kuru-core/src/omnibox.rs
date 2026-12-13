//! Pure-Rust omnibox arithmetic evaluator and `@` scope/action prefix router.
//!
//! Uses a bounded recursive-descent expression parser (no external scripts or `eval()`).

use serde::{Deserialize, Serialize};

/// Utility drawers targetable directly via `@` omnibox prefixes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum OmniboxDrawerTarget {
    Downloads,
    History,
    Proxy,
}

/// Structured intent parsed from an omnibox query string.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OmniboxIntent {
    MathPreview {
        expression: String,
        formatted_result: String,
    },
    ScopeSearch {
        scope: String,
        query: String,
    },
    OpenDrawer(OmniboxDrawerTarget),
    OpenUrl(String),
}

/// Safely evaluates a pure arithmetic expression (`= 2 + 2 * 10` or `(1024 * 8) / 2`).
///
/// Requires at least one operator (`+`, `-`, `*`, `/`, `%`, `^`) so plain numbers or IPs
/// are left untouched as normal omnibox queries.
pub fn try_eval_arithmetic(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    let (explicit_eq, expr_raw) = if let Some(rest) = trimmed.strip_prefix('=') {
        (true, rest.trim())
    } else {
        (false, trimmed)
    };

    if expr_raw.is_empty() || expr_raw.len() > 128 {
        return None;
    }

    // Reject URLs or words quickly: only digits, whitespace, '.', parens, and arithmetic operators allowed
    if expr_raw.contains("://") {
        return None;
    }
    let has_operator = expr_raw
        .char_indices()
        .any(|(idx, ch)| match ch {
            '+' | '*' | '/' | '%' | '^' => true,
            '-' => idx > 0 || explicit_eq,
            _ => false,
        });

    if !has_operator {
        return None;
    }

    let tokens = tokenize(expr_raw)?;
    let mut parser = Parser { tokens: &tokens, pos: 0 };
    let val = parser.parse_expr()?;
    if parser.pos != parser.tokens.len() || !val.is_finite() {
        return None;
    }

    Some(format_number(val))
}

/// Parses `@tabs`, `@history`, `@bookmarks`, `@proxy`, `@settings`, `@downloads`,
/// and `@ddg`/`@duck`/`@gh`/`@crates` shortcut prefixes.
pub fn parse_omnibox_intent(raw: &str) -> Option<OmniboxIntent> {
    let trimmed = raw.trim();
    if let Some(result) = try_eval_arithmetic(trimmed) {
        let expr = trimmed.strip_prefix('=').unwrap_or(trimmed).trim().to_string();
        return Some(OmniboxIntent::MathPreview {
            expression: expr,
            formatted_result: result,
        });
    }

    if !trimmed.starts_with('@') {
        return None;
    }

    let mut parts = trimmed.splitn(2, char::is_whitespace);
    let prefix = parts.next()?.to_ascii_lowercase();
    let rest = parts.next().unwrap_or("").trim().to_string();

    match prefix.as_str() {
        "@tabs" => Some(OmniboxIntent::ScopeSearch {
            scope: "tabs".into(),
            query: rest,
        }),
        "@history" => {
            if rest.is_empty() {
                Some(OmniboxIntent::OpenDrawer(OmniboxDrawerTarget::History))
            } else {
                Some(OmniboxIntent::ScopeSearch {
                    scope: "history".into(),
                    query: rest,
                })
            }
        }
        "@bookmarks" => Some(OmniboxIntent::ScopeSearch {
            scope: "bookmarks".into(),
            query: rest,
        }),
        "@proxy" => Some(OmniboxIntent::OpenDrawer(OmniboxDrawerTarget::Proxy)),
        "@downloads" => Some(OmniboxIntent::OpenDrawer(OmniboxDrawerTarget::Downloads)),
        "@settings" => Some(OmniboxIntent::OpenUrl("about:settings".into())),
        "@ddg" | "@duck" => {
            let encoded = encode_query(&rest);
            Some(OmniboxIntent::OpenUrl(format!(
                "https://duckduckgo.com/?q={encoded}"
            )))
        }
        "@gh" | "@github" => {
            let encoded = encode_query(&rest);
            Some(OmniboxIntent::OpenUrl(format!(
                "https://github.com/search?q={encoded}"
            )))
        }
        "@crates" => {
            let encoded = encode_query(&rest);
            Some(OmniboxIntent::OpenUrl(format!(
                "https://crates.io/search?q={encoded}"
            )))
        }
        _ => None,
    }
}

/// Percent-encode a search term cleanly without external URL dependencies.
pub fn encode_query(input: &str) -> String {
    let mut out = String::with_capacity(input.len() * 2);
    for b in input.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char);
            }
            b' ' => out.push('+'),
            other => {
                out.push('%');
                let hi = (other >> 4) & 0xF;
                let lo = other & 0xF;
                out.push(hex_digit(hi));
                out.push(hex_digit(lo));
            }
        }
    }
    out
}

fn hex_digit(nibble: u8) -> char {
    match nibble {
        0..=9 => (b'0' + nibble) as char,
        _ => (b'A' + (nibble - 10)) as char,
    }
}

fn format_number(val: f64) -> String {
    let cleaned = if val.abs() < 1e-12 { 0.0 } else { val };
    if (cleaned - cleaned.round()).abs() < 1e-10 && cleaned.abs() < 9_007_199_254_740_991.0 {
        return format!("{}", cleaned.round() as i64);
    }
    let formatted = format!("{cleaned:.10}");
    formatted
        .trim_end_matches('0')
        .trim_end_matches('.')
        .to_string()
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Token {
    Num(f64),
    Plus,
    Minus,
    Star,
    Slash,
    Percent,
    Caret,
    LParen,
    RParen,
}

fn tokenize(input: &str) -> Option<Vec<Token>> {
    let bytes = input.as_bytes();
    let mut tokens = Vec::new();
    let mut i = 0;

    while i < bytes.len() {
        let ch = bytes[i] as char;
        if ch.is_ascii_whitespace() {
            i += 1;
            continue;
        }
        if ch.is_ascii_digit() || ch == '.' {
            let start = i;
            let mut dots = 0usize;
            while i < bytes.len() {
                let c = bytes[i] as char;
                if c.is_ascii_digit() {
                    i += 1;
                } else if c == '.' {
                    dots += 1;
                    if dots > 1 {
                        return None;
                    }
                    i += 1;
                } else {
                    break;
                }
            }
            let num_str = &input[start..i];
            if num_str == "." {
                return None;
            }
            let num = num_str.parse::<f64>().ok()?;
            tokens.push(Token::Num(num));
            continue;
        }

        let tok = match ch {
            '+' => Token::Plus,
            '-' => Token::Minus,
            '*' => Token::Star,
            '/' => Token::Slash,
            '%' => Token::Percent,
            '^' => Token::Caret,
            '(' => Token::LParen,
            ')' => Token::RParen,
            _ => return None,
        };
        tokens.push(tok);
        i += 1;
    }

    if tokens.is_empty() {
        None
    } else {
        Some(tokens)
    }
}

struct Parser<'a> {
    tokens: &'a [Token],
    pos: usize,
}

impl<'a> Parser<'a> {
    fn peek(&self) -> Option<Token> {
        self.tokens.get(self.pos).copied()
    }

    fn parse_expr(&mut self) -> Option<f64> {
        let mut lhs = self.parse_term()?;
        while let Some(tok) = self.peek() {
            match tok {
                Token::Plus => {
                    self.pos += 1;
                    lhs += self.parse_term()?;
                }
                Token::Minus => {
                    self.pos += 1;
                    lhs -= self.parse_term()?;
                }
                _ => break,
            }
        }
        Some(lhs)
    }

    fn parse_term(&mut self) -> Option<f64> {
        let mut lhs = self.parse_power()?;
        while let Some(tok) = self.peek() {
            match tok {
                Token::Star => {
                    self.pos += 1;
                    lhs *= self.parse_power()?;
                }
                Token::Slash => {
                    self.pos += 1;
                    let rhs = self.parse_power()?;
                    if rhs.abs() < f64::EPSILON {
                        return None;
                    }
                    lhs /= rhs;
                }
                Token::Percent => {
                    self.pos += 1;
                    let rhs = self.parse_power()?;
                    if rhs.abs() < f64::EPSILON {
                        return None;
                    }
                    lhs %= rhs;
                }
                _ => break,
            }
        }
        Some(lhs)
    }

    fn parse_power(&mut self) -> Option<f64> {
        let base = self.parse_unary()?;
        if matches!(self.peek(), Some(Token::Caret)) {
            self.pos += 1;
            let exp = self.parse_power()?;
            Some(base.powf(exp))
        } else {
            Some(base)
        }
    }

    fn parse_unary(&mut self) -> Option<f64> {
        match self.peek()? {
            Token::Plus => {
                self.pos += 1;
                self.parse_unary()
            }
            Token::Minus => {
                self.pos += 1;
                self.parse_unary().map(|v| -v)
            }
            _ => self.parse_primary(),
        }
    }

    fn parse_primary(&mut self) -> Option<f64> {
        match self.peek()? {
            Token::Num(n) => {
                self.pos += 1;
                Some(n)
            }
            Token::LParen => {
                self.pos += 1;
                let inner = self.parse_expr()?;
                if matches!(self.peek(), Some(Token::RParen)) {
                    self.pos += 1;
                    Some(inner)
                } else {
                    None
                }
            }
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_arithmetic_evaluator_precedence_and_parens() {
        assert_eq!(try_eval_arithmetic("2 + 3 * 4"), Some("14".into()));
        assert_eq!(try_eval_arithmetic("= (1024 * 64) / 8"), Some("8192".into()));
        assert_eq!(try_eval_arithmetic("2^10"), Some("1024".into()));
        assert_eq!(try_eval_arithmetic("-5 + 12.5"), Some("7.5".into()));
        assert_eq!(try_eval_arithmetic("10 % 3"), Some("1".into()));
        assert_eq!(try_eval_arithmetic("10 / 0"), None);
        assert_eq!(try_eval_arithmetic("127.0.0.1"), None);
        assert_eq!(try_eval_arithmetic("https://example.com/1+2"), None);
    }

    #[test]
    fn test_at_prefix_router() {
        assert_eq!(
            parse_omnibox_intent("@tabs servo"),
            Some(OmniboxIntent::ScopeSearch {
                scope: "tabs".into(),
                query: "servo".into(),
            })
        );
        assert_eq!(
            parse_omnibox_intent("@proxy"),
            Some(OmniboxIntent::OpenDrawer(OmniboxDrawerTarget::Proxy))
        );
        assert_eq!(
            parse_omnibox_intent("@gh rust adblock"),
            Some(OmniboxIntent::OpenUrl(
                "https://github.com/search?q=rust+adblock".into()
            ))
        );
        assert_eq!(
            parse_omnibox_intent("@settings"),
            Some(OmniboxIntent::OpenUrl("about:settings".into()))
        );
    }
}
