use errare::Error;

#[derive(Error)]
#[display(not_a_string)]
struct BadDisplay;

fn main() {}
