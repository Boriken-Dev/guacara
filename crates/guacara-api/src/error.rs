//! A provider's faults, by status. What is not a fault (missing, locked, waiting) is an
//! [`Outcome`](crate::Outcome), never one of these. A message names a field or a setting and never holds a value.

use guatiao::Status;
use guatiao::library::ProviderError;

/// The provider does not do what was asked.
#[must_use]
pub fn unsupported(why: impl AsRef<str>) -> ProviderError {
    ProviderError::new(Status::GUATIAO_ERR_UNSUPPORTED, why.as_ref())
}

/// A name, a field or a setting the provider cannot use.
#[must_use]
pub fn bad_value(why: impl AsRef<str>) -> ProviderError {
    ProviderError::new(Status::GUATIAO_ERR_BAD_VALUE, why.as_ref())
}

/// Something failed that the provider did not expect: a program that crashed, an answer it could not read.
#[must_use]
pub fn internal(why: impl AsRef<str>) -> ProviderError {
    ProviderError::new(Status::GUATIAO_ERR_INTERNAL, why.as_ref())
}

/// Whether `error` says the provider does not do what was asked.
#[must_use]
pub fn is_unsupported(error: &ProviderError) -> bool {
    error.status == Status::GUATIAO_ERR_UNSUPPORTED
}
