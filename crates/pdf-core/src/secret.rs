use std::fmt;

use serde::{Deserialize, Deserializer};
use zeroize::Zeroizing;

/// Mot de passe de document. La mémoire est effacée à la libération. Le type
/// n'implémente pas `Serialize`, et son `Debug` masque la valeur : il ne peut
/// donc pas finir dans un journal ni dans un fichier de flux de travail.
#[derive(Clone)]
pub struct Password(Zeroizing<String>);

impl Password {
    pub fn new(value: impl Into<String>) -> Self {
        Password(Zeroizing::new(value.into()))
    }

    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for Password {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Password(***)")
    }
}

impl<'de> Deserialize<'de> for Password {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let s = String::deserialize(d)?;
        Ok(Password(Zeroizing::new(s)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn debug_never_reveals_value() {
        let p = Password::new("tr3s-secret");
        assert_eq!(format!("{p:?}"), "Password(***)");
        assert!(!format!("{:?}", Some(p)).contains("tr3s"));
    }
}
