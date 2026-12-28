use axum::response::{IntoResponse, Response};
use http::StatusCode;

/// A generic error type for RPC handlers. This type wraps an `anyhow::Error` and implements
/// `IntoResponse`, so that the `?` operator can be used in RPC handlers to return errors that will
/// be converted into HTTP responses.
pub struct RpcError(anyhow::Error);

impl IntoResponse for RpcError {
    fn into_response(self) -> Response {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("Something went wrong: {}", self.0),
        )
            .into_response()
    }
}

impl<E> From<E> for RpcError
where
    E: Into<anyhow::Error>,
{
    fn from(err: E) -> Self {
        Self(err.into())
    }
}
