pub enum Value {
    Map(Vec<(String, Value)>),
    Str(String),
    Int(i32),
    Float(f32),
    U64(u64),
}

impl Value {
    pub fn get(&self, key: &str) -> Option<&Value> {
        match self {
            Value::Map(m) => m.iter().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }

    pub fn path(&self, keys: &[&str]) -> Option<&Value> {
        keys.iter().try_fold(self, |v, k| v.get(k))
    }

    pub fn entries(&self) -> &[(String, Value)] {
        match self {
            Value::Map(m) => m,
            _ => &[],
        }
    }

    pub fn str(&self) -> Option<&str> {
        match self {
            Value::Str(s) => Some(s),
            _ => None,
        }
    }

    pub fn int(&self) -> Option<i64> {
        match self {
            Value::Int(i) => Some(*i as i64),
            Value::U64(u) => Some(*u as i64),
            Value::Float(f) => Some(*f as i64),
            _ => None,
        }
    }
}

struct Parser<'a> {
    b: &'a [u8],
    i: usize,
}

impl<'a> Parser<'a> {
    fn cstr(&mut self) -> Option<String> {
        let len = self.b.get(self.i..)?.iter().position(|&c| c == 0)?;
        let s = String::from_utf8_lossy(&self.b[self.i..self.i + len]).into_owned();
        self.i += len + 1;
        Some(s)
    }

    fn bytes<const N: usize>(&mut self) -> Option<[u8; N]> {
        let a = self.b.get(self.i..self.i + N)?.try_into().ok()?;
        self.i += N;
        Some(a)
    }

    fn map(&mut self, depth: usize) -> Option<Value> {
        if depth > 32 {
            return None;
        }
        let mut m = Vec::new();
        loop {
            let t = *self.b.get(self.i)?;
            self.i += 1;
            if t == 8 {
                return Some(Value::Map(m));
            }
            let key = self.cstr()?;
            let v = match t {
                0 => self.map(depth + 1)?,
                1 => Value::Str(self.cstr()?),
                2 => Value::Int(i32::from_le_bytes(self.bytes()?)),
                3 => Value::Float(f32::from_le_bytes(self.bytes()?)),
                7 => Value::U64(u64::from_le_bytes(self.bytes()?)),
                _ => return None,
            };
            m.push((key, v));
        }
    }
}

pub fn parse(b: &[u8]) -> Option<Value> {
    let mut p = Parser { b, i: 0 };
    let mut m = Vec::new();
    while p.i < b.len() {
        let t = b[p.i];
        if t == 8 {
            break;
        }
        p.i += 1;
        let key = p.cstr()?;
        let v = match t {
            0 => p.map(1)?,
            1 => Value::Str(p.cstr()?),
            2 => Value::Int(i32::from_le_bytes(p.bytes()?)),
            _ => return None,
        };
        m.push((key, v));
    }
    Some(Value::Map(m))
}
