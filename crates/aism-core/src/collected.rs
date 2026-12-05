/// A non-fatal problem found while reading, such as a broken line.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct Warning {
    pub message: String,
    /// Where it happened, e.g. `"line 120"`.
    pub location: Option<String>,
}

impl Warning {
    pub fn new(message: impl Into<String>) -> Self {
        Warning {
            message: message.into(),
            location: None,
        }
    }

    pub fn at(mut self, location: impl Into<String>) -> Self {
        self.location = Some(location.into());
        self
    }
}

/// A value together with the warnings collected while producing it.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct Collected<T> {
    pub value: T,
    pub warnings: Vec<Warning>,
}

impl<T> Collected<T> {
    pub fn new(value: T) -> Self {
        Collected {
            value,
            warnings: Vec::new(),
        }
    }

    pub fn with_warnings(mut self, warnings: Vec<Warning>) -> Self {
        self.warnings = warnings;
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn carries_warnings_with_value() {
        let c = Collected::new(1).with_warnings(vec![Warning::new("bad line").at("line 3")]);
        assert_eq!(c.value, 1);
        assert_eq!(c.warnings[0].location.as_deref(), Some("line 3"));
    }

    #[test]
    fn starts_without_warnings() {
        assert!(Collected::new(()).warnings.is_empty());
    }
}
