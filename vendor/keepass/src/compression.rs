use flate2::bufread::GzDecoder;
use zeroize::Zeroizing;

pub(crate) const MAX_DECOMPRESSED: usize = 32 * 1024 * 1024;

pub(crate) fn resource_limit() -> std::io::Error {
    std::io::Error::new(std::io::ErrorKind::OutOfMemory, "import resource limit")
}
#[cfg(feature = "save_kdbx4")]
use flate2::write::GzEncoder;
#[cfg(feature = "save_kdbx4")]
use flate2::Compression as Flate2Compression;
use std::io::Read;
#[cfg(feature = "save_kdbx4")]
use std::io::Write;

pub trait Compression {
    #[cfg(feature = "save_kdbx4")]
    fn compress(&self, in_buffer: &[u8]) -> Result<Vec<u8>, std::io::Error>;
    fn decompress(&self, in_buffer: &[u8]) -> Result<Vec<u8>, std::io::Error>;
}

pub struct NoCompression;

impl Compression for NoCompression {
    #[cfg(feature = "save_kdbx4")]
    fn compress(&self, in_buffer: &[u8]) -> Result<Vec<u8>, std::io::Error> {
        Ok(in_buffer.to_vec())
    }
    fn decompress(&self, in_buffer: &[u8]) -> Result<Vec<u8>, std::io::Error> {
        if in_buffer.len() > MAX_DECOMPRESSED {
            return Err(resource_limit());
        }
        Ok(in_buffer.to_vec())
    }
}

pub struct GZipCompression;

impl Compression for GZipCompression {
    #[cfg(feature = "save_kdbx4")]
    fn compress(&self, in_buffer: &[u8]) -> Result<Vec<u8>, std::io::Error> {
        let mut res = Vec::new();
        let mut encoder = GzEncoder::new(&mut res, Flate2Compression::default());
        encoder.write_all(in_buffer)?;
        encoder.flush()?;
        encoder.finish()?;
        Ok(res)
    }
    fn decompress(&self, in_buffer: &[u8]) -> Result<Vec<u8>, std::io::Error> {
        let mut res = Zeroizing::new(Vec::new());
        let mut decoder = GzDecoder::new(in_buffer);
        let mut chunk = Zeroizing::new([0u8; 8192]);
        loop {
            let n = decoder.read(&mut *chunk)?;
            if n == 0 {
                break;
            }
            if res.len().saturating_add(n) > MAX_DECOMPRESSED {
                return Err(resource_limit());
            }
            res.extend_from_slice(chunk.get(..n).ok_or_else(|| {
                std::io::Error::new(
                    std::io::ErrorKind::InvalidData,
                    "invalid decompressor length",
                )
            })?);
        }
        if !decoder.into_inner().is_empty() {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                "trailing gzip data",
            ));
        }
        Ok(std::mem::take(&mut *res))
    }
}

#[cfg(test)]
mod import_tests {
    use super::*;
    use std::io::Write;
    fn gzip(data: &[u8]) -> Vec<u8> {
        let mut g = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
        g.write_all(data).unwrap();
        g.finish().unwrap()
    }
    #[test]
    fn import_gzip_rejects_trailing_members_and_truncation() {
        let good = gzip(b"synthetic text");
        assert_eq!(
            GZipCompression.decompress(&good).unwrap(),
            b"synthetic text"
        );
        let mut two = good.clone();
        two.extend(gzip(b"another member"));
        assert!(GZipCompression.decompress(&two).is_err());
        let mut garbage = good.clone();
        garbage.push(0);
        assert!(GZipCompression.decompress(&garbage).is_err());
        assert!(GZipCompression.decompress(&good[..good.len() - 1]).is_err());
    }
    #[test]
    fn import_decompression_limits_output() {
        let big = vec![b'x'; MAX_DECOMPRESSED + 1];
        assert_eq!(
            NoCompression.decompress(&big).unwrap_err().kind(),
            std::io::ErrorKind::OutOfMemory
        );
        assert_eq!(
            GZipCompression.decompress(&gzip(&big)).unwrap_err().kind(),
            std::io::ErrorKind::OutOfMemory
        );
    }
}
