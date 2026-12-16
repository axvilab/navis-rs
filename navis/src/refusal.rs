//! Why the user may not do something: what a policy or an `allowed` says with
//! `Access::deny("Paid orders can't be deleted")`. What is refused with a reason shows disabled,
//! with the reason; a plain no, a status or `deny_as_not_found` hides it.

use std::collections::{BTreeMap, HashMap};

use laravel::auth::{Ability, Authenticatable};
use laravel::http::{Request, StatusCode};
use serde_json::Value;

use crate::resource::Kind;

/// Whether the user may, and why not: the framework's own answer.
#[doc(hidden)]
pub type Answer = laravel::auth::Access;

/// A refusal's reason as the answer to the request, for the script, as JSON.
pub(crate) const HEADER: &str = "navis-refused";

/// A policy method's whole answer, where the framework's `can` keeps only yes or no.
///
/// # Errors
///
/// When the user can't be loaded or the policy method fails.
#[doc(hidden)]
pub async fn decided<U: Authenticatable, Args: Send, M>(
    request: &Request,
    ability: impl Ability<U, Args, M>,
    args: Args,
) -> laravel::Result<Answer> {
    ability.check(request.user::<U>().await?.as_ref(), args).await
}

/// A refusal that says nothing, such as for what the resource doesn't offer at all.
pub(crate) fn no() -> Answer {
    Answer::from(false)
}

/// The reason a refusal gives, as the application wrote it; none for a plain one, whose text is
/// the framework's own, and for a status.
pub(crate) fn reason(answer: &Answer) -> Option<String> {
    if *answer == no() {
        return None;
    }
    let error = answer.clone().authorize().err()?;
    if *answer == Answer::deny_with_status(error.status()) {
        return None;
    }
    Some(error.to_string()).filter(|reason| !reason.trim().is_empty())
}

/// What two answers allow together. A plain refusal wins over one with a reason: the reason is
/// for those who could do it but for that.
pub(crate) fn both(one: Answer, other: Answer) -> Answer {
    if one.allowed() || (!other.allowed() && reason(&other).is_none()) {
        other
    } else {
        one
    }
}

/// Whether an answer settles it, whatever another one says: a plain refusal.
pub(crate) fn is_plain(answer: &Answer) -> bool {
    !answer.allowed() && reason(answer).is_none()
}

/// A refused request's error, a 403 that keeps the reason.
#[derive(Debug)]
pub(crate) struct Refused(String);

impl std::fmt::Display for Refused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Refused {}

/// The error for what `answer` refuses: a 403 with its reason when it gives one, else the status
/// it names, a 404 for `deny_as_not_found`, or a plain 403.
pub(crate) fn error(answer: &Answer) -> laravel::Error {
    if let Some(reason) = reason(answer) {
        return because(Some(reason));
    }
    let refused = answer.clone().authorize().err();
    laravel::abort(refused.map_or(StatusCode::FORBIDDEN, |error| error.status()))
}

fn because(reason: Option<String>) -> laravel::Error {
    match reason {
        Some(reason) => laravel::Error::new(StatusCode::FORBIDDEN, Refused(reason)),
        None => laravel::abort(StatusCode::FORBIDDEN),
    }
}

/// The reason a 403 carries, as the application wrote it.
pub(crate) fn reason_of(error: &laravel::Error) -> Option<&str> {
    error.downcast_ref::<Refused>().map(|refused| refused.0.as_str())
}

/// The records an action was refused on: how many, and the reasons given, each once.
#[derive(Debug, Default)]
pub(crate) struct Refusals {
    pub count: u64,
    pub reasons: Vec<String>,
}

impl Refusals {
    pub(crate) fn add(&mut self, answer: &Answer) {
        self.count += 1;
        if let Some(reason) = reason(answer)
            && !self.reasons.contains(&reason)
        {
            self.reasons.push(reason);
        }
    }

    /// The 403 of an action that ran on none of its records.
    pub(crate) fn error(&self) -> laravel::Error {
        because(self.reasons.first().cloned())
    }
}

/// Settles the buttons that run an action on a record ([`Button::action`](crate::block::Button))
/// among `nodes`, serialized blocks, for the user of `request`: one refused with a reason gets
/// it, as `refused`, and one the user may not press goes, as one whose record is gone does. Each
/// resource reads its buttons' records with one query. A button of an action its resource doesn't
/// list is left for the template, which says so.
pub(crate) async fn settle_buttons(
    settings: &crate::panel::Settings,
    request: &Request,
    nodes: &mut Value,
) -> laravel::Result<()> {
    let mut asked: BTreeMap<String, Vec<(String, String)>> = BTreeMap::new();
    asked_in(nodes, &mut asked);
    if asked.is_empty() {
        return Ok(());
    }
    let lang = crate::shell::language(settings, request);
    let mut answers: HashMap<(String, String, String), Option<String>> = HashMap::new();
    for (slug, mut buttons) in asked {
        let Some(resource) = settings.resources.get(&slug) else {
            continue;
        };
        buttons.retain(|(action, _)| resource.action(Kind::Row, action).is_some());
        if buttons.is_empty() {
            continue;
        }
        let found = if resource.may_view(request).await? {
            resource.may_run_on(request, &buttons).await?
        } else {
            vec![no(); buttons.len()]
        };
        for ((action, key), answer) in buttons.into_iter().zip(found) {
            let refused = match reason(&answer) {
                Some(reason) => Some(settings.i18n.get(&lang, &reason, &[])),
                None if answer.allowed() => None,
                None => Some(String::new()),
            };
            answers.insert((slug.clone(), action, key), refused);
        }
    }
    settle(nodes, &answers);
    Ok(())
}

/// The resource, the action and the record's key of a block that is such a button.
fn names(node: &Value) -> Option<(String, String, String)> {
    if node["kind"] != "button" {
        return None;
    }
    let action = &node["props"]["action"];
    let name = |part: &str| action[part].as_str().map(str::to_owned);
    Some((name("resource")?, name("name")?, name("key")?))
}

/// The blocks inside a block: its children, and those it holds at its ends.
const HELD: [&str; 2] = ["actions", "footer"];

fn asked_in(nodes: &Value, asked: &mut BTreeMap<String, Vec<(String, String)>>) {
    for node in nodes.as_array().into_iter().flatten() {
        if let Some((resource, action, key)) = names(node) {
            let buttons = asked.entry(resource).or_default();
            if !buttons.contains(&(action.clone(), key.clone())) {
                buttons.push((action, key));
            }
            continue;
        }
        asked_in(&node["children"], asked);
        for held in HELD {
            asked_in(&node["props"][held], asked);
        }
    }
}

/// Gives each button its answer: none runs, an empty text goes, any other is its reason.
fn settle(nodes: &mut Value, answers: &HashMap<(String, String, String), Option<String>>) {
    let Some(nodes) = nodes.as_array_mut() else {
        return;
    };
    nodes.retain_mut(|node| {
        let Some(answer) = names(node).and_then(|names| answers.get(&names)) else {
            if let Some(children) = node.get_mut("children") {
                settle(children, answers);
            }
            for held in HELD {
                if let Some(blocks) = node.get_mut("props").and_then(|props| props.get_mut(held)) {
                    settle(blocks, answers);
                }
            }
            return true;
        };
        if let Some(reason) = answer {
            node["props"]["refused"] = Value::from(reason.clone());
        }
        answer.as_ref().is_none_or(|reason| !reason.is_empty())
    });
}

#[cfg(test)]
mod tests {
    use super::{Answer, both, error, is_plain, reason, reason_of};

    #[test]
    fn only_the_applications_own_words_are_a_reason() {
        assert_eq!(reason(&Answer::deny("Paid already")).as_deref(), Some("Paid already"));
        // Its own words, though they are a status's too.
        assert_eq!(reason(&Answer::deny("Forbidden")).as_deref(), Some("Forbidden"));
        for silent in [
            Answer::allow(),
            Answer::from(false),
            Answer::deny("This action is unauthorized."),
            Answer::deny(" "),
            Answer::deny_with_status(403),
            Answer::deny_with_status(409),
            Answer::deny_as_not_found(),
        ] {
            assert_eq!(reason(&silent), None, "{silent:?}");
        }
    }

    #[test]
    fn a_plain_refusal_wins_over_a_reason() {
        let why = || Answer::deny("Paid already");
        let (yes, no) = (Answer::allow, || Answer::from(false));
        assert!(both(yes(), yes()).allowed());
        assert_eq!(both(yes(), why()), why());
        assert_eq!(both(why(), yes()), why());
        assert_eq!(both(why(), Answer::deny("Shipped already")), why());
        assert!(is_plain(&both(why(), no())));
        assert!(is_plain(&both(no(), why())));
        assert!(!is_plain(&why()));
    }

    #[test]
    fn a_refused_request_keeps_the_reason() {
        let refused = error(&Answer::deny("Paid already"));
        assert_eq!(refused.status(), 403);
        assert_eq!(reason_of(&refused), Some("Paid already"));
        let plain = error(&Answer::from(false));
        assert_eq!(plain.status(), 403);
        assert_eq!(reason_of(&plain), None);
    }

    #[test]
    fn a_refusal_that_names_a_status_answers_with_it() {
        let hidden = error(&Answer::deny_as_not_found());
        assert_eq!(hidden.status(), 404);
        assert_eq!(reason_of(&hidden), None);
        assert_eq!(error(&Answer::deny_with_status(409)).status(), 409);
    }
}
