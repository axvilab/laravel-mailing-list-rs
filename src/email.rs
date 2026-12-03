//! Email addresses as the package stores and compares them.

use std::fmt;

/// An email address, trimmed and lowercased once, so every list, driver and unique key agrees on
/// what "the same address" means.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Email(String);

impl Email {
    /// Checks and normalizes `input`.
    ///
    /// The check is deliberately loose: one `@`, something on both sides, a dot in the domain, no
    /// spaces, at most 254 characters. Whether the address exists is what the confirmation email
    /// finds out.
    ///
    /// # Errors
    ///
    /// When `input` doesn't look like an email address.
    pub fn parse(input: &str) -> laravel::Result<Self> {
        let email = input.trim().to_lowercase();
        let invalid = || laravel::Error::msg(format!("`{}` isn't an email address", input.trim()));
        if email.len() > 254 || email.chars().any(char::is_whitespace) {
            return Err(invalid());
        }
        let Some((local, domain)) = email.split_once('@') else {
            return Err(invalid());
        };
        if local.is_empty() || domain.contains('@') || !domain.contains('.') {
            return Err(invalid());
        }
        if domain.starts_with('.') || domain.ends_with('.') {
            return Err(invalid());
        }
        Ok(Self(email))
    }

    /// The address as a string.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for Email {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::Email;

    #[test]
    fn normalizes_and_checks() {
        assert_eq!(Email::parse("  Ann@Example.COM ").unwrap().as_str(), "ann@example.com");
        for bad in [
            "",
            "ann",
            "ann@",
            "@example.com",
            "ann@example",
            "a b@example.com",
            "a@b@c.com",
            "a@.com",
        ] {
            assert!(Email::parse(bad).is_err(), "{bad}");
        }
    }
}
