//! Byte-level reading and writing of the save files: little-endian integers and reals without padding,
//! fixed-size name fields, matrices and section marks.

use super::SaveError;

/// A field of N bytes holding a text that ends at the first zero byte. The bytes after the
/// terminator are unspecified: they are kept as read, so that a file written back is byte-identical, and
/// [`Name::new`] fills them with zeros.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct Name<const N: usize>(pub [u8; N]);

/// A 32-byte name field.
pub type Name32 = Name<32>;
/// The 120-byte title field of the main file head.
pub type Name120 = Name<120>;
/// The 128-byte location name field.
pub type Name128 = Name<128>;

impl<const N: usize> Default for Name<N> {
    fn default() -> Self {
        Name([0; N])
    }
}

impl<const N: usize> Name<N> {
    /// A name holding `text` cut to N − 1 bytes, zeros after it.
    pub fn new(text: impl AsRef<[u8]>) -> Self {
        let t = text.as_ref();
        let n = t.len().min(N - 1);
        let mut b = [0; N];
        b[..n].copy_from_slice(&t[..n]);
        Name(b)
    }

    /// The text: the bytes before the first zero (all N bytes when there is none).
    pub fn text(&self) -> &[u8] {
        let end = self.0.iter().position(|&b| b == 0).unwrap_or(N);
        &self.0[..end]
    }

    /// The text as a lossy UTF-8 string.
    pub fn to_str_lossy(&self) -> String {
        String::from_utf8_lossy(self.text()).into_owned()
    }

    /// Whether the text is empty.
    pub fn is_empty(&self) -> bool {
        self.0[0] == 0
    }

    /// The same text with zeros after the terminator (the form a writer SHOULD write).
    pub fn normalized(&self) -> Self {
        Name::new(self.text())
    }

    /// Clears the unspecified bytes after the terminator.
    pub fn normalize(&mut self) {
        *self = self.normalized();
    }
}

impl<const N: usize> std::fmt::Debug for Name<N> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{:?}", self.to_str_lossy())
    }
}

/// A pose: three axis vectors, the first being the facing direction, and the position.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Matrix {
    pub axes: [[f32; 3]; 3],
    pub pos: [f32; 3],
}

impl Matrix {
    /// The identity orientation at `pos`.
    pub fn at(pos: [f32; 3]) -> Matrix {
        Matrix {
            axes: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
            pos,
        }
    }

    /// The heading of an upright thing in degrees, 0 ≤ h < 360: atan2(first.y, first.x).
    pub fn heading_deg(&self) -> f64 {
        let [x, y, _] = self.axes[0];
        let h = (y as f64).atan2(x as f64).to_degrees();
        if h < 0.0 { h + 360.0 } else { h }
    }
}

/// A reader over the bytes of one save file. Every read checks the end of the data.
pub struct Reader<'a> {
    buf: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    pub fn new(buf: &'a [u8]) -> Reader<'a> {
        Reader { buf, pos: 0 }
    }

    /// The current offset.
    pub fn pos(&self) -> usize {
        self.pos
    }

    /// The bytes not yet read.
    pub fn rest(&self) -> &'a [u8] {
        &self.buf[self.pos..]
    }

    /// Whether every byte has been read.
    pub fn at_end(&self) -> bool {
        self.pos == self.buf.len()
    }

    pub fn bytes(&mut self, n: usize) -> Result<&'a [u8], SaveError> {
        if self.buf.len() - self.pos < n {
            return Err(SaveError::Eof { at: self.pos });
        }
        let s = &self.buf[self.pos..self.pos + n];
        self.pos += n;
        Ok(s)
    }

    pub fn array<const N: usize>(&mut self) -> Result<[u8; N], SaveError> {
        let mut a = [0; N];
        a.copy_from_slice(self.bytes(N)?);
        Ok(a)
    }

    pub fn u8(&mut self) -> Result<u8, SaveError> {
        Ok(self.bytes(1)?[0])
    }

    pub fn u16(&mut self) -> Result<u16, SaveError> {
        Ok(u16::from_le_bytes(self.array()?))
    }

    pub fn u32(&mut self) -> Result<u32, SaveError> {
        Ok(u32::from_le_bytes(self.array()?))
    }

    pub fn i32(&mut self) -> Result<i32, SaveError> {
        Ok(i32::from_le_bytes(self.array()?))
    }

    pub fn f32(&mut self) -> Result<f32, SaveError> {
        Ok(f32::from_bits(self.u32()?))
    }

    pub fn u32s<const N: usize>(&mut self) -> Result<[u32; N], SaveError> {
        let mut a = [0; N];
        for v in &mut a {
            *v = self.u32()?;
        }
        Ok(a)
    }

    pub fn i32s<const N: usize>(&mut self) -> Result<[i32; N], SaveError> {
        let mut a = [0; N];
        for v in &mut a {
            *v = self.i32()?;
        }
        Ok(a)
    }

    pub fn f32s<const N: usize>(&mut self) -> Result<[f32; N], SaveError> {
        let mut a = [0.0; N];
        for v in &mut a {
            *v = self.f32()?;
        }
        Ok(a)
    }

    pub fn name<const N: usize>(&mut self) -> Result<Name<N>, SaveError> {
        Ok(Name(self.array()?))
    }

    pub fn matrix(&mut self) -> Result<Matrix, SaveError> {
        let a = self.f32s::<3>()?;
        let b = self.f32s::<3>()?;
        let c = self.f32s::<3>()?;
        let pos = self.f32s::<3>()?;
        Ok(Matrix {
            axes: [a, b, c],
            pos,
        })
    }

    /// A section mark that MUST have the value `expected`.
    pub fn mark(&mut self, expected: u32) -> Result<(), SaveError> {
        let at = self.pos;
        let found = self.u32()?;
        if found != expected {
            return Err(SaveError::Mark {
                at,
                expected,
                found,
            });
        }
        Ok(())
    }

    /// A presence word: 0 or 1.
    pub fn presence(&mut self) -> Result<bool, SaveError> {
        let at = self.pos;
        match self.u32()? {
            0 => Ok(false),
            1 => Ok(true),
            found => Err(SaveError::Presence { at, found }),
        }
    }

    /// A count that must not exceed `max` (a guard against damaged files: no count of a valid file comes near it).
    pub fn count(&mut self, what: &'static str, max: u32) -> Result<usize, SaveError> {
        let at = self.pos;
        let v = self.u32()?;
        if v > max {
            return Err(SaveError::Value { at, what, value: v });
        }
        Ok(v as usize)
    }

    /// The next u32 without consuming it.
    pub fn peek_u32(&self) -> Option<u32> {
        self.buf
            .get(self.pos..self.pos + 4)
            .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }
}

/// A writer producing the bytes of one save file.
#[derive(Default)]
pub struct Writer {
    pub out: Vec<u8>,
}

impl Writer {
    pub fn new() -> Writer {
        Writer::default()
    }

    pub fn bytes(&mut self, b: &[u8]) {
        self.out.extend_from_slice(b);
    }

    pub fn u8(&mut self, v: u8) {
        self.out.push(v);
    }

    pub fn u16(&mut self, v: u16) {
        self.bytes(&v.to_le_bytes());
    }

    pub fn u32(&mut self, v: u32) {
        self.bytes(&v.to_le_bytes());
    }

    pub fn i32(&mut self, v: i32) {
        self.bytes(&v.to_le_bytes());
    }

    pub fn f32(&mut self, v: f32) {
        self.u32(v.to_bits());
    }

    pub fn u32s(&mut self, v: &[u32]) {
        for &x in v {
            self.u32(x);
        }
    }

    pub fn i32s(&mut self, v: &[i32]) {
        for &x in v {
            self.i32(x);
        }
    }

    pub fn f32s(&mut self, v: &[f32]) {
        for &x in v {
            self.f32(x);
        }
    }

    pub fn name<const N: usize>(&mut self, n: &Name<N>) {
        self.bytes(&n.0);
    }

    pub fn matrix(&mut self, m: &Matrix) {
        for a in &m.axes {
            self.f32s(a);
        }
        self.f32s(&m.pos);
    }

    pub fn presence(&mut self, p: bool) {
        self.u32(p as u32);
    }

    pub fn count(&mut self, n: usize) {
        self.u32(n as u32);
    }
}
