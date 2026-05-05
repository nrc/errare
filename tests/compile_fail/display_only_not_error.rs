use errare::Display;

#[derive(Display)]
struct NotAnError;

fn main() {
    let _: &dyn core::error::Error = &NotAnError;
}
