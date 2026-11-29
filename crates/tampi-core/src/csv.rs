//! Minimal CSV record writer and reader for the cleanup log. One record is one line.

use crate::{Error, Result};

/// Joins `fields` into one CSV record with no trailing newline.
///
/// A field is quoted only if it contains `,`, `"`, a carriage return or a line feed, or starts or ends with a
/// space. Quotes inside a quoted field are doubled.
pub fn write_record(fields: &[&str]) -> String {
    let mut out = String::new();
    for (i, field) in fields.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        let needs_quotes = field.contains([',', '"', '\r', '\n']) || field.starts_with(' ') || field.ends_with(' ');
        if needs_quotes {
            out.push('"');
            out.push_str(&field.replace('"', "\"\""));
            out.push('"');
        } else {
            out.push_str(field);
        }
    }
    out
}

/// Splits one CSV record written by [`write_record`] back into its fields.
///
/// # Errors
/// Returns [`Error::Cleanup`] for an unterminated quote, or for text between a closing quote and the next comma.
pub fn parse_record(line: &str) -> Result<Vec<String>> {
    let mut fields = Vec::new();
    let mut chars = line.chars().peekable();
    loop {
        let mut field = String::new();
        if chars.peek() == Some(&'"') {
            chars.next();
            loop {
                match chars.next() {
                    None => return Err(Error::Cleanup(format!("unterminated quote in CSV record: {line}"))),
                    Some('"') if chars.peek() == Some(&'"') => {
                        chars.next();
                        field.push('"');
                    }
                    Some('"') => break,
                    Some(c) => field.push(c),
                }
            }
            if !matches!(chars.peek(), None | Some(',')) {
                return Err(Error::Cleanup(format!("text after a closing quote in CSV record: {line}")));
            }
        } else {
            while let Some(&c) = chars.peek() {
                if c == ',' {
                    break;
                }
                field.push(c);
                chars.next();
            }
        }
        fields.push(field);
        if chars.next().is_none() {
            return Ok(fields);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn csv_round_trips_commas_quotes_and_unicode() {
        let fields = ["a,b", "say \"hi\"", "daun é.jpg", "", " lead"];
        let line = write_record(&fields);
        let parsed = parse_record(&line).unwrap();
        assert_eq!(parsed, fields);
    }

    #[test]
    fn plain_fields_are_not_quoted() {
        assert_eq!(write_record(&["a", "b"]), "a,b");
    }

    #[test]
    fn unterminated_quote_is_an_error() {
        assert!(parse_record("\"abc").is_err());
    }
}
