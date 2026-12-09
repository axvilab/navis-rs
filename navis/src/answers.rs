//! The policy's answers while one request is handled: a table asks the same questions about each
//! row for its edit link, its page and each of its actions, and a policy may query the database
//! to answer. Each question about a record is asked once a request.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};

use laravel::http::{Next, Request, Response, middleware};

/// The answers given so far, by question and record key.
#[derive(Default)]
pub(crate) struct Answers(Mutex<HashMap<(String, String), bool>>);

/// Gives the request a place for the policy's answers.
#[middleware]
pub(crate) async fn remember_answers(mut request: Request, next: Next) -> Response {
    request.extensions_mut().insert(Arc::new(Answers::default()));
    next.run(request).await
}

/// The answer to `question` about the record with this key: the one given earlier in the
/// request, or what `ask` says now. A request that didn't pass through the panel's middleware
/// asks each time.
pub(crate) async fn answer(
    request: &Request,
    question: &str,
    key: String,
    ask: impl Future<Output = laravel::Result<bool>>,
) -> laravel::Result<bool> {
    let Some(answers) = request.extension::<Arc<Answers>>() else {
        return ask.await;
    };
    let asked = (question.to_owned(), key);
    let known = answers
        .0
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .get(&asked)
        .copied();
    if let Some(known) = known {
        return Ok(known);
    }
    let answer = ask.await?;
    answers
        .0
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .insert(asked, answer);
    Ok(answer)
}
