use errare::Error;

#[derive(Debug, Error)]
#[trace(wat)]
pub struct Bad(String);

fn main() {}
