//! Greets people.

/// `None` without a name.
pub fn greet(name: &str) -> Option<String> {
    if name.is_empty() {
        return None;
    }
    Some(format!("Hello, {name}!"))
}

#[cfg(test)]
mod tests {
    use super::*;

    mod greeting {
        use super::*;

        #[test]
        fn ac_001_greets_by_name() {
            assert_eq!(greet("Ada").as_deref(), Some("Hello, Ada!"));
        }

        #[test]
        fn ac_002_needs_a_name() {
            assert_eq!(greet(""), None);
        }
    }

    #[test]
    fn keeps_spaces_in_a_name() {
        assert!(greet("Ada  Lovelace").unwrap().contains("Ada  Lovelace"));
    }
}
