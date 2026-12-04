//! Synchronous block interface; writes require an explicit writable backend.
#[derive(Clone, Copy)]
pub struct Geometry {
    pub blocks: u64,
    pub block_bytes: usize,
    pub max_transfer: u32,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Error { Geometry, Range, Buffer, TransferLimit, Io }

pub trait Backend {
    fn geometry(&self) -> Geometry;
    // Implementations must still validate their hardware-specific limits.
    fn read_raw(&mut self, lba: u64, count: u32, dst: &mut [u8]) -> Result<(), Error>;
}

pub struct Device<B>(B);
impl<B: Backend> Device<B> {
    pub fn new(backend: B) -> Result<Self, Error> {
        let d = Self(backend);
        d.capacity()?;
        Ok(d)
    }
    pub fn geometry(&self) -> Geometry { self.0.geometry() }
    pub fn capacity(&self) -> Result<u64, Error> {
        let g = self.geometry();
        if g.blocks == 0 || g.block_bytes < 512 || !g.block_bytes.is_power_of_two() || g.max_transfer == 0 {
            return Err(Error::Geometry);
        }
        g.blocks.checked_mul(g.block_bytes as u64).ok_or(Error::Geometry)
    }
    pub fn read_blocks(&mut self, lba: u64, count: u32, dst: &mut [u8]) -> Result<(), Error> {
        self.capacity()?;
        let g = self.geometry();
        if count == 0 || lba >= g.blocks || u64::from(count) > g.blocks - lba { return Err(Error::Range); }
        if count > g.max_transfer { return Err(Error::TransferLimit); }
        let bytes = (count as usize).checked_mul(g.block_bytes).ok_or(Error::Buffer)?;
        if dst.len() != bytes { return Err(Error::Buffer); }
        self.0.read_raw(lba, count, dst)
    }
    // All bounds are validated before the first I/O. Caller supplies one sector
    // of scratch memory for partial sectors; aligned runs go directly to dst.
    // On I/O failure, earlier bytes may have been filled; discard the result.
    pub fn read_at(&mut self, mut offset: u64, mut dst: &mut [u8], scratch: &mut [u8]) -> Result<(), Error> {
        let capacity = self.capacity()?;
        let g = self.geometry();
        if offset > capacity || dst.len() as u64 > capacity - offset { return Err(Error::Range); }
        if dst.is_empty() { return Ok(()); }
        let bs = g.block_bytes;
        if scratch.len() < bs { return Err(Error::Buffer); }
        while !dst.is_empty() {
            let lba = offset / bs as u64;
            let within = (offset % bs as u64) as usize;
            let n;
            if within == 0 && dst.len() >= bs {
                let count = (dst.len() / bs).min(g.max_transfer as usize) as u32;
                n = count as usize * bs;
                self.read_blocks(lba, count, &mut dst[..n])?;
            } else {
                n = (bs - within).min(dst.len());
                self.read_blocks(lba, 1, &mut scratch[..bs])?;
                dst[..n].copy_from_slice(&scratch[within..within+n]);
            }
            offset += n as u64;
            let (_, rest) = dst.split_at_mut(n);
            dst = rest;
        }
        Ok(())
    }
    pub fn into_inner(self) -> B { self.0 }
}

// Only the explicitly write-capable backend may implement this trait.
// Partition views and all filesystem drivers remain read-only.
pub trait WriteBackend: Backend {
    fn write_raw(&mut self, lba:u64, count:u32, src:&[u8])->Result<(),Error>;
    fn flush_raw(&mut self)->Result<(),Error>;
}
impl<B:WriteBackend> Device<B> {
    pub fn write_blocks(&mut self,lba:u64,count:u32,src:&[u8])->Result<(),Error>{
        self.capacity()?;
        let g=self.geometry();
        if count==0 || lba>=g.blocks || u64::from(count)>g.blocks-lba{return Err(Error::Range);}
        if count>g.max_transfer{return Err(Error::TransferLimit);}
        if (count as usize).checked_mul(g.block_bytes)!=Some(src.len()){return Err(Error::Buffer);}
        self.0.write_raw(lba,count,src)
    }
    pub fn flush(&mut self)->Result<(),Error>{self.0.flush_raw()}
}
