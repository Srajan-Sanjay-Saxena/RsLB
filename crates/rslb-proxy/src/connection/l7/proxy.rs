//! One HTTP request: pick a backend, forward the request, return the
//! backend's response, and turn failures into HTTP error responses.

use std::{convert::Infallible, net::SocketAddr, sync::Arc};

use bytes::Bytes;
use http_body_util::{BodyExt, Full};
use hyper::{
    body::Incoming, header::HOST, http::request::Parts, Request, Response, StatusCode, Uri,
};
use hyper_util::client::legacy::{connect::Connect, Client};

use rslb_pool::{NodeSelector, Pool};

use super::upstream::Upstream;
use crate::connection::ActiveGuard;

/// Why forwarding a request to the backend failed.
enum ForwardError {
    /// Connecting to the backend or sending the request failed.
    RequestFailed(hyper_util::client::legacy::Error),
    /// The backend responded, but reading its body failed.
    ResponseBodyFailed(hyper::Error),
}

/// Proxy one client request to a backend. Never fails: every error becomes
/// an HTTP error response.
pub(super) async fn proxy_request<S, C>(
    request: Request<Incoming>,
    pool: Arc<Pool<S>>,
    upstream: Upstream<C>,
) -> Result<Response<Full<Bytes>>, Infallible>
where
    S: NodeSelector + 'static,
    C: Connect + Clone + Send + Sync + 'static,
{
    println!("Received request: {} {}", request.method(), request.uri());

    // 1. Select backend.
    let Some(node) = pool.pick_node() else {
        return Ok(error_response(
            StatusCode::SERVICE_UNAVAILABLE,
            "No available backend",
        ));
    };

    let backend_address = node.config.address;

    println!("Selected backend: {backend_address}");

    // 2. Track this request.
    // in_flight is decremented automatically when this handler exits.
    let _connection_guard = ActiveGuard::new(&pool.total_assigned, &node.in_flight);

    // 3. Separate request metadata and body.
    let (mut parts, body) = request.into_parts();

    // 4. Collect incoming request body.
    let request_body = match collect_request_body(body).await {
        Ok(body) => body,
        Err(response) => return Ok(response),
    };

    // 5. Construct backend URI.
    parts.uri = match build_backend_uri(&parts, upstream.scheme, backend_address) {
        Ok(uri) => uri,
        Err(response) => return Ok(response),
    };

    // Update Host header.
    if let Ok(host) = backend_address.to_string().parse() {
        parts.headers.insert(HOST, host);
    }

    // 6. Forward request and map failures to HTTP errors.
    match forward_request(parts, request_body, backend_address, &upstream.client).await {
        Ok(response) => Ok(response),

        Err(ForwardError::RequestFailed(error)) => {
            eprintln!("Backend request failed ({backend_address}): {error}");

            Ok(error_response(
                StatusCode::BAD_GATEWAY,
                "Backend connection failed",
            ))
        }

        Err(ForwardError::ResponseBodyFailed(error)) => {
            eprintln!("Failed to read backend response: {error}");

            Ok(error_response(
                StatusCode::BAD_GATEWAY,
                "Failed to read backend response",
            ))
        }
    }

    // _connection_guard is dropped here.
    // in_flight is decremented automatically.
}

/// Read the whole client request body. On failure, returns the 400 response
/// to send back.
async fn collect_request_body(body: Incoming) -> Result<Bytes, Response<Full<Bytes>>> {
    match body.collect().await {
        Ok(collected) => Ok(collected.to_bytes()),
        Err(error) => {
            eprintln!("Failed to read client request body: {error}");

            Err(error_response(
                StatusCode::BAD_REQUEST,
                "Failed to read request body",
            ))
        }
    }
}

/// The backend URI: the backend's scheme and address with the client's path
/// and query. On failure, returns the 502 response to send back.
fn build_backend_uri(
    parts: &Parts,
    scheme: &str,
    backend_address: SocketAddr,
) -> Result<Uri, Response<Full<Bytes>>> {
    let path_and_query = parts
        .uri
        .path_and_query()
        .map(|value| value.as_str())
        .unwrap_or("/");

    match format!("{scheme}://{backend_address}{path_and_query}").parse() {
        Ok(uri) => Ok(uri),
        Err(error) => {
            eprintln!("Invalid backend URI: {error}");

            Err(error_response(
                StatusCode::BAD_GATEWAY,
                "Invalid backend URI",
            ))
        }
    }
}

/// Send the request to the backend and collect its response.
async fn forward_request<C>(
    parts: Parts,
    request_body: Bytes,
    backend_address: SocketAddr,
    backend_client: &Client<C, Full<Bytes>>,
) -> Result<Response<Full<Bytes>>, ForwardError>
where
    C: Connect + Clone + Send + Sync + 'static,
{
    // Reconstruct request.
    let backend_request = Request::from_parts(parts, Full::new(request_body));

    // Forward request.
    let backend_response = backend_client
        .request(backend_request)
        .await
        .map_err(ForwardError::RequestFailed)?;

    println!("Received response from {backend_address}");

    // Collect backend response body.
    let (response_parts, response_body) = backend_response.into_parts();

    let response_body = response_body
        .collect()
        .await
        .map_err(ForwardError::ResponseBodyFailed)?
        .to_bytes();

    // Reconstruct response for client.
    Ok(Response::from_parts(
        response_parts,
        Full::new(response_body),
    ))
}

fn error_response(status: StatusCode, message: &'static str) -> Response<Full<Bytes>> {
    let mut response = Response::new(Full::new(Bytes::from(message)));

    *response.status_mut() = status;

    response
}
