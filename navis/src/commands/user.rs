//! `navis:user`: makes a user of the panel, as [`Panel::make_user`](crate::Panel::make_user)
//! says.

use std::any::Any;
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use laravel::console::{Console, PromptError, clap};
use laravel::container::Inject;
use laravel::db::col;
use laravel::hash::Password;
use laravel::model::Model;
use laravel::validation::{Validate, ValidationError};

use super::refuse;
use crate::PanelUser;
use crate::panel::State;

/// What `navis:user` asked for, as the handler of [`Panel::make_user`](crate::Panel::make_user)
/// gets it: checked, and the email in lower case, as the sign-in page looks it up.
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct NewUser {
    /// The user's name.
    pub name: String,
    /// The email address they sign in with, which no other user has.
    pub email: String,
    /// The password they chose. A `PasswordHash` column stores its hash.
    pub password: Password,
}

type Boxed<T> = Pin<Box<dyn Future<Output = T> + Send>>;

/// How the application makes a user of the panel, its type forgotten.
#[derive(Clone)]
pub(crate) struct UserMaker {
    make: Arc<dyn Fn(NewUser) -> Boxed<laravel::Result<Made>> + Send + Sync>,
    is_taken: fn(String) -> Boxed<laravel::Result<bool>>,
}

/// A user just made.
struct Made {
    user: Box<dyn Any + Send>,
    may_enter: bool,
}

impl UserMaker {
    pub(crate) fn of<U, F, Fut>(handler: F) -> Self
    where
        U: PanelUser + Model,
        F: Fn(NewUser) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = laravel::Result<U>> + Send + 'static,
    {
        Self {
            make: Arc::new(move |new| {
                let making = handler(new);
                Box::pin(async move {
                    let user = making.await?;
                    Ok(Made {
                        may_enter: user.can_access_panel(),
                        user: Box::new(user),
                    })
                })
            }),
            is_taken: |email| Box::pin(is_taken::<U>(email)),
        }
    }
}

/// Whether a user of type `U` has this email: any row of the table, one a scope hides too, as a
/// unique index sees them all. No for a model without an `email` column.
async fn is_taken<U: Model>(email: String) -> laravel::Result<bool> {
    let Some(column) = U::META.columns.iter().find(|column| column.field == "email") else {
        return Ok(false);
    };
    let connection = match U::META.connection {
        Some(name) => laravel::db::connection(name)?,
        None => laravel::db::default_connection()?,
    };
    connection
        .table(U::META.table)
        .filter(col(column.name).eq(email))
        .exists()
        .await
}

/// Make a user who may sign in to the panel.
///
/// Asks for a name, an email address and a password, so it needs a terminal.
#[derive(clap::Parser)]
#[command(name = "navis:user")]
pub(super) struct MakeUser;

#[laravel::console::command]
impl MakeUser {
    async fn handle(
        self,
        maker: Inject<UserMaker>,
        state: Inject<State>,
        console: &mut Console,
    ) -> laravel::Result<u8> {
        let new = match ask(&maker, console).await {
            Ok(new) => new,
            Err(error) if matches!(error.downcast_ref(), Some(PromptError::NonInteractive(_))) => {
                return Ok(refuse(
                    console,
                    "`navis:user` asks for a password, so it needs a terminal, and there is none here: run it by hand \
                     (in a container, `docker exec -it`), or make the user in a seeder",
                ));
            }
            Err(error) => return Err(error),
        };
        let email = new.email.clone();
        let made = (maker.make)(new).await?;
        console.success(format!("User `{email}` created."));
        if !made.may_enter {
            console.warn(
                "They may not enter the panel: `can_access_panel` says no. Change the user so that it says yes, or \
                 make such users in `Panel::make_user`.",
            );
            return Ok(0);
        }
        if state
            .0
            .verification
            .is_some_and(|verification| !(verification.verified)(&*made.user))
        {
            console.info("The panel will ask them to verify their email address first.");
        }
        console.info(format!("They sign in at {}.", laravel::url::to(&state.0.url("/login"))));
        Ok(0)
    }
}

/// Asks for the user's details, each again until it is right.
async fn ask(maker: &UserMaker, console: &mut Console) -> laravel::Result<NewUser> {
    let name = console.ask("What is the user's name?").required(true).await?;
    let email = loop {
        let typed = console
            .ask("What is their email address?")
            .placeholder("you@example.com")
            .required(true)
            .await?;
        // The sign-in page looks for the address in lower case.
        let email = typed.trim().to_lowercase();
        if !passes(&ChosenEmail { email: email.clone() }, console).await? {
            continue;
        }
        if (maker.is_taken)(email.clone()).await? {
            console.error(format!("`{email}` already has a user."));
            continue;
        }
        break email;
    };
    let password = loop {
        let typed = console.password("Choose a password").required(true).await?;
        let password = Password::from(typed.as_str());
        let chosen = ChosenPassword { password };
        if !passes(&chosen, console).await? {
            continue;
        }
        if console.password("The same password again").required(true).await? == typed {
            break chosen.password;
        }
        console.error("The two passwords differ.");
    };
    Ok(NewUser {
        name: name.trim().to_owned(),
        email,
        password,
    })
}

#[derive(Validate)]
struct ChosenEmail {
    #[validate(email)]
    email: String,
}

/// Held to the application's `PasswordRule`, as the panel's own forms are.
#[derive(Validate)]
struct ChosenPassword {
    #[validate(password)]
    password: Password,
}

/// Whether an answer passes its rules; what is wrong with it goes to the console.
async fn passes<T: Validate + Sync>(answer: &T, console: &mut Console) -> laravel::Result<bool> {
    match answer.validate().await {
        Ok(()) => Ok(true),
        Err(ValidationError::Invalid(wrong)) => {
            for message in wrong.errors().values().flatten() {
                console.error(message);
            }
            Ok(false)
        }
        Err(ValidationError::Failed(error)) => Err(error),
    }
}
