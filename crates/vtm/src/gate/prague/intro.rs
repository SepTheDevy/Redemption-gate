//! Offline copy of the user's Bink intro. Each frame can be read independently.
//! Keep only the YUV buffer; the graphics card scales the picture. Audio uses the normal game mixer.
use super::super::canvas::Canvas;
use flate2::read::ZlibDecoder;
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::Path;
use vtm_video::yuv::Terms;

const W: usize = 640;
const H: usize = 346;
const PIXELS: usize = W * H;
const PLANES: usize = PIXELS * 3 / 2;
const FPS: u64 = 15;

pub(in crate::gate) struct Intro {
    stream: File,
    offsets: Vec<(u64, usize)>,
    planes: Vec<u8>,
    terms: Terms,
}

impl Intro {
    pub fn open(path: &Path) -> io::Result<Self> {
        let mut stream = File::open(path)?;
        let mut header = [0u8; 16];
        stream.read_exact(&mut header)?;
        let bad = || io::Error::new(io::ErrorKind::InvalidData, "Invalid Prague intro cache");
        if &header[..4] != b"RGV1"
            || header[4..8] != (W as u32).to_le_bytes()
            || header[8..12] != (H as u32).to_le_bytes()
            || header[12..] != (FPS as u32).to_le_bytes()
        {
            return Err(bad());
        }
        let mut offsets = vec![];
        let len = stream.metadata()?.len();
        let mut pos = 16;
        while pos < len {
            let mut size = [0; 4];
            stream.read_exact(&mut size)?;
            let n = u32::from_le_bytes(size) as usize;
            pos += 4;
            if n == 0 || n > PLANES + 1024 || pos + n as u64 > len || offsets.len() > 9000 {
                return Err(bad());
            }
            offsets.push((pos, n));
            pos += n as u64;
            stream.seek(SeekFrom::Start(pos))?;
        }
        if offsets.is_empty() {
            return Err(bad());
        }
        Ok(Self {
            stream,
            offsets,
            planes: vec![0; PLANES],
            terms: Terms::new(),
        })
    }
    pub fn duration(&self) -> u32 {
        (self.offsets.len() as u64 * 1000 / FPS) as u32
    }
    /// One picture of the film, rows from the top.
    fn unpack(&mut self, frame: usize) -> io::Result<Vec<u8>> {
        let (pos, n) = self.offsets[frame];
        self.stream.seek(SeekFrom::Start(pos))?;
        let mut decoder = ZlibDecoder::new((&mut self.stream).take(n as u64));
        decoder.read_exact(&mut self.planes)?;
        let (y, uv) = self.planes.split_at(PIXELS);
        let (u, v) = uv.split_at(PIXELS / 4);
        let mut pixels = Vec::with_capacity(PIXELS * 4);
        for (i, &light) in y.iter().enumerate() {
            let chroma = i / W / 2 * (W / 2) + i % W / 2;
            let [r, g, b] = self.terms.rgb(light, u[chroma], v[chroma]);
            pixels.extend([r, g, b, 255]);
        }
        Ok(pixels)
    }
    pub fn draw(&mut self, c: &mut Canvas, ms: u32) -> io::Result<()> {
        let (w, h) = c.size();
        c.rect(c.whole(), 0xff000000);
        let (w, h) = (w as f32, h as f32);
        let (dw, dh) = if w * H as f32 > h * W as f32 {
            ((h * W as f32 / H as f32).round(), h)
        } else {
            (w, (w * H as f32 / W as f32).round())
        };
        let area = [((w - dw) / 2.).floor(), ((h - dh) / 2.).floor(), dw, dh];
        let frame = ((u64::from(ms) * FPS / 1000) as usize).min(self.offsets.len() - 1);
        let mut wrong = None;
        let key = (self.offsets.len(), frame);
        c.scene(key, (W as u32, H as u32), area, || {
            self.unpack(frame).map_err(|e| wrong = Some(e)).ok()
        });
        wrong.map_or(Ok(()), Err)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "requires local Prague media in VTM_DATA"]
    fn intro_keeps_the_first_middle_and_final_frame_seekable() {
        let root = std::path::PathBuf::from(std::env::var_os("VTM_DATA").unwrap());
        let mut intro = Intro::open(&root.join("Video/Prague.rgv")).unwrap();
        assert_eq!(intro.duration(), 156200);
        // Asset length alone doesn't catch tags the legacy MP3 reader cannot skip.
        let audio = std::fs::read(root.join("Sounds/Dialog/PragueOverture.mp3")).unwrap();
        let info = vtm_audio::info::stream_info(&audio, vtm_audio::info::FileKind::Mp3, 0).unwrap();
        assert!(info.total_ms.abs_diff(u64::from(intro.duration())) < 100);
        assert!(vtm_audio::mp3::walk(&audio).unwrap().frames.len() > 5_900);
        for frame in [0, 1221, intro.offsets.len() - 1, 16] {
            let pixels = intro.unpack(frame).unwrap();
            assert_eq!(pixels.len(), W * H * 4);
            if frame == 1221 {
                assert!(pixels.chunks_exact(4).any(|p| p[1] > 40));
            }
        }
    }
}
