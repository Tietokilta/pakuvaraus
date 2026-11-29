use super::{NonEmptyText, ParseError};
use serde::{Deserialize, Serialize};

macro_rules! nonemptytext_newtype {
    ($(
        $(#[$meta:meta])*
        $name:ident($max:tt) $(validate_with $validate:expr)?;
    )+) => {
        $(
            $(#[$meta])*
            #[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, sqlx::Type, utoipa::ToSchema)]
            #[sqlx(transparent)]
            #[schema(value_type = String, min_length = 1, max_length = $max)]
            #[serde(try_from = "String")]
            pub struct $name(NonEmptyText<$max>);

            impl $name {
                pub fn as_str(&self) -> &str {
                    self.0.as_str()
                }
            }
            impl TryFrom<String> for $name {
                type Error = ParseError;

                fn try_from(value: String) -> Result<Self, Self::Error> {
                    let text = value.trim().to_owned().try_into()?;
                    $(
                        let validate: fn(&str) -> Result<(), ParseError> = $validate;
                        validate(text.as_str())?;
                    )?
                    Ok(Self(text))
                }
            }

            impl From<$name> for String {
                fn from(value: $name) -> String {
                    value.0.into()
                }
            }

            impl std::fmt::Display for $name {
                fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                    std::fmt::Display::fmt(&self.0, f)
                }
            }
        )+
    }
}

nonemptytext_newtype!(
    Username(64);
    FullName(512);
    Address(128);
);
