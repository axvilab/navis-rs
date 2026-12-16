//! The kind of a morph-to's record in an input struct.
//!
//! The framework reads a form only into types it validates, and `MorphType`, which a model keeps
//! in the relation's type column, isn't one of them. [`MorphKind`] is that column's value as a
//! form sends it.

use laravel::model::{FillValue, Morph, MorphType};
use laravel::validation::__private::{Decoded, Project, ProjectContext};
use laravel::validation::InputValue;
use serde::{Deserialize, Serialize};

/// The type column of a morph-to as an input struct takes it: the column's own type, wrapped.
/// It fills the column, and reads only the morph names the `#[morph]` enum lists.
///
/// ```
/// # use laravel::model::{MorphTo, MorphType, model, morph};
/// use navis::MorphKind;
///
/// # #[model] pub struct Post { pub id: i64 }
/// # #[morph] pub enum Commentable { Post(Post) }
/// #[model]
/// pub struct Comment {
///     pub id: i64,
///     pub body: String,
///     pub commentable_type: MorphType<Commentable>,
///     pub commentable_id: i64,
///     #[morph_to]
///     pub commentable: MorphTo<Commentable>,
/// }
///
/// #[laravel::input(fills = Comment)]
/// #[validate(anyone)]
/// pub struct StoreComment {
///     pub body: String,
///     pub commentable_type: MorphKind<MorphType<Commentable>>,
///     pub commentable_id: i64,
/// }
/// ```
///
/// Where the model's columns may be empty, so may the input's:
/// `MorphKind<Option<MorphType<Commentable>>>` beside `Option<i64>`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct MorphKind<T>(pub T);

/// What the type column of a morph-to holds: `MorphType<E>`, or an `Option` of one.
pub trait MorphColumnType {
    /// The morph name it holds.
    #[doc(hidden)]
    fn morph_name(&self) -> Option<&'static str>;
}

impl<E> MorphColumnType for MorphType<E> {
    fn morph_name(&self) -> Option<&'static str> {
        Some(self.name())
    }
}

impl<E> MorphColumnType for Option<MorphType<E>> {
    fn morph_name(&self) -> Option<&'static str> {
        self.map(MorphType::name)
    }
}

impl<T: MorphColumnType> Project for MorphKind<T> {
    fn project<'a>(&'a self, _raw: Option<&'a InputValue>, _cx: &ProjectContext) -> Decoded<'a> {
        match self.0.morph_name() {
            Some(name) => Decoded::String(name.to_owned()),
            None => Decoded::Null,
        }
    }
}

impl<E: Morph> FillValue<MorphType<E>> for MorphKind<MorphType<E>> {
    async fn fill(self) -> laravel::Result<MorphType<E>> {
        Ok(self.0)
    }
}

impl<E: Morph> FillValue<Option<MorphType<E>>> for MorphKind<MorphType<E>> {
    async fn fill(self) -> laravel::Result<Option<MorphType<E>>> {
        Ok(Some(self.0))
    }
}

impl<E: Morph> FillValue<Option<MorphType<E>>> for MorphKind<Option<MorphType<E>>> {
    async fn fill(self) -> laravel::Result<Option<MorphType<E>>> {
        Ok(self.0)
    }
}
