//! The routes under a resource's or a page's own address. They are written out for each by name,
//! `/orders/{key}` rather than `/{resource}/{key}`: a route made only of parameters would take
//! every address of the host for a panel at the root, the files of `public/` and the packages'
//! assets under `/vendor` among them, which the framework serves only where no route matches.

use laravel::axum::extract::FromRequestParts;
use laravel::http::{Middleware, Next};
use serde::de::DeserializeOwned;

use super::*;

/// The resource or page whose address a route is under, with the route's own parameters after it:
/// what [`Address`] reads.
#[derive(Clone)]
pub(crate) struct Under(Arc<str>);

impl Under {
    pub(crate) fn new(slug: &str) -> Self {
        Self(Arc::from(slug))
    }
}

/// The parameters of a route under [`Under`], the resource's or page's address first.
#[derive(Clone)]
struct UnderParams(Vec<(String, String)>);

impl Middleware for Under {
    async fn handle(&self, mut request: Request, next: Next) -> laravel::Result<Response> {
        let mut params = vec![("resource".to_owned(), self.0.to_string())];
        if let Some(route) = request.current_route() {
            params.extend(route.params().iter().cloned());
        }
        request.extensions_mut().insert(UnderParams(params));
        Ok(next.run(request).await)
    }
}

/// The parameters of a route under a resource's or a page's address, that address first, as the
/// framework's `Params` gives them on a route that has it as a parameter: `Address((slug, key))`.
pub(crate) struct Address<T>(pub T);

impl<T: DeserializeOwned + Send, S: Send + Sync> FromRequestParts<S> for Address<T> {
    type Rejection = laravel::Error;

    async fn from_request_parts(parts: &mut Parts, _: &S) -> Result<Self, Self::Rejection> {
        let Some(UnderParams(params)) = parts.extensions.get::<UnderParams>() else {
            return Err(laravel::Error::msg(
                "Navis: a route under a resource's address is registered without `Under`",
            ));
        };
        // One value alone, as the framework's `Params<String>` reads it; several as a tuple.
        let values: Vec<Value> = params.iter().map(|(_, value)| Value::from(value.as_str())).collect();
        let values = match <[Value; 1]>::try_from(values) {
            Ok([one]) => one,
            Err(several) => Value::Array(several),
        };
        serde_json::from_value(values).map(Self).map_err(|error| {
            laravel::Error::msg(format!("Navis: the route's parameters don't fit its handler: {error}"))
        })
    }
}

/// An address under the panel's path that no route takes: a guest is sent to sign in, as at any of
/// the panel's addresses, so what exists isn't told apart from what doesn't before signing in; a
/// signed-in user gets the panel's 404, drawn as its own with the panel's policy.
pub(crate) async fn nowhere<U: PanelUser>(
    auth: Auth<U>,
    state: Inject<State>,
    raw: laravel::axum::extract::Request,
) -> laravel::Result<Response> {
    let (_, request) = split(raw).await?;
    match enter(&auth, &state, &request).await? {
        Ok(_) => Err(laravel::abort(404)),
        Err(response) => Ok(response),
    }
}
