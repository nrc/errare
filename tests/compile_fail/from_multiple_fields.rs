use errare::Error;

#[derive(Error)]
pub enum EnumUnitFrom {
    #[from]
    Unit,
}

fn main() {}
