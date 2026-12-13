use std::fmt;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

macro_rules! define_id {
    ($name:ident, $doc:expr) => {
        #[doc = $doc]
        #[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
        #[repr(transparent)]
        pub struct $name(pub Uuid);

        impl $name {
            #[inline]
            pub fn new() -> Self {
                Self(Uuid::new_v4())
            }

            #[inline]
            pub fn from_u128(v: u128) -> Self {
                Self(Uuid::from_u128(v))
            }

            #[inline]
            pub fn as_u128(&self) -> u128 {
                self.0.as_u128()
            }

            #[inline]
            pub fn nil() -> Self {
                Self(Uuid::nil())
            }

            #[inline]
            pub fn as_bytes(&self) -> &[u8; 16] {
                self.0.as_bytes()
            }
        }

        impl Default for $name {
            #[inline]
            fn default() -> Self {
                Self::new()
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                write!(f, "{}", self.0)
            }
        }

        impl fmt::Debug for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                write!(f, "{}({})", stringify!($name), self.0)
            }
        }

        impl From<Uuid> for $name {
            #[inline]
            fn from(u: Uuid) -> Self {
                Self(u)
            }
        }

        impl From<$name> for Uuid {
            #[inline]
            fn from(id: $name) -> Self {
                id.0
            }
        }
    };
}

define_id!(TabId, "Unique typed identifier for a browser tab.");
define_id!(GroupId, "Unique typed identifier for a tab group / island.");
define_id!(WorkspaceId, "Unique typed identifier for a workspace partition.");
define_id!(ProxyProfileId, "Unique typed identifier for a proxy routing profile.");

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_ids_are_unique_and_non_nil() {
        let t1 = TabId::new();
        let t2 = TabId::new();
        assert_ne!(t1, t2);
        assert_ne!(t1, TabId::nil());
    }

    #[test]
    fn test_serialization_roundtrip() {
        let tab = TabId::new();
        let json = serde_json::to_string(&tab).unwrap();
        let deserialized: TabId = serde_json::from_str(&json).unwrap();
        assert_eq!(tab, deserialized);
    }
}
