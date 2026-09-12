//! T043 — Validations côté serveur pour l'authentification.
//!
//! Fonctions de validation pour username, email et mot de passe.
//! Les messages d'erreur sont en français et user-friendly.

/// Erreur de validation avec un message user-friendly en français.
#[derive(Debug, Clone, PartialEq)]
pub struct ValidationError {
    pub message: String,
}

impl std::fmt::Display for ValidationError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.message)
    }
}

impl std::error::Error for ValidationError {}

/// Valide un nom d'utilisateur :
/// - 3 à 32 caractères
/// - Alphanumérique + `_`, `-`, `.`
pub fn validate_username(s: &str) -> Result<(), ValidationError> {
    let len = s.len();
    if len < 3 {
        return Err(ValidationError {
            message: "Le nom d'utilisateur doit faire au moins 3 caractères".to_string(),
        });
    }
    if len > 32 {
        return Err(ValidationError {
            message: "Le nom d'utilisateur ne peut pas dépasser 32 caractères".to_string(),
        });
    }
    if !s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-' || c == '.') {
        return Err(ValidationError {
            message: "Le nom d'utilisateur ne peut contenir que des lettres, des chiffres, '_', '-' et '.'"
                .to_string(),
        });
    }
    Ok(())
}

/// Valide une adresse email :
/// - Doit contenir un `@`
/// - La partie après le `@` doit contenir au moins un point
/// - La partie locale et le domaine ne doivent pas être vides
pub fn validate_email(s: &str) -> Result<(), ValidationError> {
    let parts: Vec<&str> = s.splitn(2, '@').collect();
    if parts.len() != 2 || parts[0].is_empty() || parts[1].is_empty() {
        return Err(ValidationError {
            message: "Adresse email invalide".to_string(),
        });
    }
    let domain = parts[1];
    if !domain.contains('.') {
        return Err(ValidationError {
            message: "Le domaine de l'email doit contenir au moins un point".to_string(),
        });
    }
    Ok(())
}

/// Valide un mot de passe :
/// - Minimum 8 caractères
pub fn validate_password(s: &str) -> Result<(), ValidationError> {
    if s.len() < 8 {
        return Err(ValidationError {
            message: "Le mot de passe doit faire au moins 8 caractères".to_string(),
        });
    }
    Ok(())
}

// --- T044 : Tests unitaires ---

#[cfg(test)]
mod tests {
    use super::*;

    // --- validate_username ---

    #[test]
    fn test_username_valid_simple() {
        assert!(validate_username("alice").is_ok());
    }

    #[test]
    fn test_username_valid_with_specials() {
        assert!(validate_username("alice_123").is_ok());
        assert!(validate_username("bob.dev").is_ok());
        assert!(validate_username("carol-42").is_ok());
    }

    #[test]
    fn test_username_too_short() {
        let err = validate_username("ab").unwrap_err();
        assert!(err.message.contains("3 caractères"));
    }

    #[test]
    fn test_username_too_long() {
        let long = "a".repeat(33);
        let err = validate_username(&long).unwrap_err();
        assert!(err.message.contains("32 caractères"));
    }

    #[test]
    fn test_username_invalid_chars() {
        let err = validate_username("alice!").unwrap_err();
        assert!(err.message.contains("ne peut contenir que"));
    }

    #[test]
    fn test_username_empty() {
        assert!(validate_username("").is_err());
    }

    // --- validate_email ---

    #[test]
    fn test_email_valid() {
        assert!(validate_email("alice@example.com").is_ok());
        assert!(validate_email("bob.doe@sub.domain.org").is_ok());
    }

    #[test]
    fn test_email_no_at() {
        let err = validate_email("alice").unwrap_err();
        assert!(err.message.contains("invalide"));
    }

    #[test]
    fn test_email_empty_local() {
        let err = validate_email("alice@").unwrap_err();
        assert!(err.message.contains("invalide"));
    }

    #[test]
    fn test_email_no_dot_in_domain() {
        let err = validate_email("alice@localhost").unwrap_err();
        assert!(err.message.contains("point"));
    }

    #[test]
    fn test_email_empty() {
        assert!(validate_email("").is_err());
    }

    // --- validate_password ---

    #[test]
    fn test_password_valid() {
        assert!(validate_password("12345678").is_ok());
        assert!(validate_password("abcdefgh").is_ok());
        assert!(validate_password("very-long-secure-password-123").is_ok());
    }

    #[test]
    fn test_password_too_short() {
        let err = validate_password("short").unwrap_err();
        assert!(err.message.contains("8 caractères"));
    }

    #[test]
    fn test_password_empty() {
        assert!(validate_password("").is_err());
    }
}