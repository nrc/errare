use errare::Error;

#[derive(Debug, Error)]
#[trace(yes, no)]
pub struct Bad(String);

fn main() {}
