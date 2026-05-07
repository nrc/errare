use errare::Error;

#[derive(Debug, Error)]
#[from]
pub struct UnitFrom;

#[derive(Debug, Error)]
#[from]
pub struct EmptyBracesFrom {}

#[derive(Debug, Error)]
pub enum EnumFrom {
    #[from]
    Unit,
    #[from]
    Empty {},
}

#[derive(Debug, Error)]
#[from(.code = 99)]
pub struct AllDefaultsNamed {
    pub code: u32,
}

#[derive(Debug, Error)]
#[from(.0 = 99)]
pub struct AllDefaultsTuple(pub u32);

fn main() {}
