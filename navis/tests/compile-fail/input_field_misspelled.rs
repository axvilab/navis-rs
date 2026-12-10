// A page form's field is named by its input struct, so a misspelled one doesn't compile.
use navis::InputForm;

#[derive(serde::Deserialize, navis::Fields)]
pub struct Message {
    pub body: String,
}

fn main() {
    let _ = InputForm::<Message>::new().field(Message::bdy);
}
