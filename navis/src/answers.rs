//! The policy's answers while one request is handled: a table asks the same questions about each
//! row for its edit link, its page and each of its actions, and a policy may query the database
//! to answer. Each question about a record is asked once a request.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};

use laravel::http::{Next, Request, Response, middleware};

use crate::refusal::Answer;

/// The answers given so far, by question and record key.
#[derive(Default)]
pub(crate) struct Answers(Mutex<HashMap<(String, String), Answer>>);

/// Gives the request a place for the policy's answers.
#[middleware]
pub(crate) async fn remember_answers(mut request: Request, next: Next) -> Response {
    request.extensions_mut().insert(Arc::new(Answers::default()));
    next.run(request).await
}

impl Answers {
    fn known(&self, asked: &(String, String)) -> Option<Answer> {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(asked)
            .cloned()
    }

    fn keep(&self, asked: (String, String), answer: Answer) {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(asked, answer);
    }
}

/// The answer to `question` about the record with this key: the one given earlier in the
/// request, or what `ask` says now. A request that didn't pass through the panel's middleware
/// asks each time.
pub(crate) async fn answer(
    request: &Request,
    question: &str,
    key: String,
    ask: impl Future<Output = laravel::Result<Answer>>,
) -> laravel::Result<Answer> {
    let Some(answers) = request.extension::<Arc<Answers>>() else {
        return ask.await;
    };
    let asked = (question.to_owned(), key);
    if let Some(known) = answers.known(&asked) {
        return Ok(known);
    }
    let answer = ask.await?;
    answers.keep(asked, answer.clone());
    Ok(answer)
}

/// [`answer`] to a question about no record, which needs nothing to wait for.
pub(crate) fn answer_now(
    request: &Request,
    question: &str,
    ask: impl FnOnce() -> laravel::Result<bool>,
) -> laravel::Result<bool> {
    let Some(answers) = request.extension::<Arc<Answers>>() else {
        return ask();
    };
    let asked = (question.to_owned(), String::new());
    if let Some(known) = answers.known(&asked) {
        return Ok(known.allowed());
    }
    let answer = ask()?;
    answers.keep(asked, Answer::from(answer));
    Ok(answer)
}

/// Forgets the answers given so far, as after an action that may have changed the records they
/// are about.
pub(crate) fn forget(request: &Request) {
    if let Some(answers) = request.extension::<Arc<Answers>>() {
        answers.0.lock().unwrap_or_else(PoisonError::into_inner).clear();
    }
}
