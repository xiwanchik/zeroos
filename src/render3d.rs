//! Fixed-size software 3D scene, no floating point or allocation.
//! Orthographic projection, two-sided triangles, exact depth interpolation.
pub const SIDE: u32 = 64;
const BG: u32 = 0x101c2c;
const CUBE: [(i64,i64,i64);8] = [(-1,-1,-1),(1,-1,-1),(1,1,-1),(-1,1,-1),(-1,-1,1),(1,-1,1),(1,1,1),(-1,1,1)];
const FACES: [([usize;4],u32);6] = [([0,1,2,3],0x64d9ef),([4,5,6,7],0x315b91),([0,1,5,4],0x72efbd),([3,2,6,7],0x287a67),([0,3,7,4],0xe9a45b),([1,2,6,5],0xa95d45)];
#[derive(Clone,Copy)]
struct Vertex { x:i64, y:i64, z:i64 }
fn project((x,y,z):(i64,i64,i64))->Vertex {
    Vertex{x:2*(32+12*x+7*z),y:2*(32+12*y-5*z),z:-7*x+5*y+12*z}
}
fn edge(a:Vertex,b:Vertex,x:i64,y:i64)->i64 {(b.x-a.x)*(y-a.y)-(b.y-a.y)*(x-a.x)}
fn sample(a:Vertex,b:Vertex,c:Vertex,x:i64,y:i64)->Option<(i64,i64)> {
    let area=edge(a,b,c.x,c.y);
    if area==0{return None;}
    let sign=if area>0{1}else{-1};
    let wa=sign*edge(b,c,x,y);let wb=sign*edge(c,a,x,y);let wc=sign*edge(a,b,x,y);
    if wa<0||wb<0||wc<0{return None;}
    Some((wa*a.z+wb*b.z+wc*c.z,sign*area))
}
fn pixel(vertices:&[Vertex;8],x:u32,y:u32,reverse:bool)->u32 {
    let (x,y)=(i64::from(x)*2+1,i64::from(y)*2+1);
    let mut best:Option<(i64,i64,u32)>=None;
    for i in 0..12usize {
        let t=if reverse{11-i}else{i};
        let (face,color)=FACES[t/2];let [a,b,c]=if t%2==0{[face[0],face[1],face[2]]}else{[face[0],face[2],face[3]]};
        if let Some((n,d))=sample(vertices[a],vertices[b],vertices[c],x,y) {
            // Exact rational comparison; color resolves equal-depth edges consistently.
            if best.is_none_or(|(bn,bd,bc)| n*bd<bn*d || (n*bd==bn*d && color<bc)) {best=Some((n,d,color));}
        }
    }
    best.map_or(BG,|(_,_,c)|c)
}
pub fn render(mut put:impl FnMut(u32,u32,u32))->bool {
    let v=CUBE.map(project);let mut count=0;
    for y in 0..SIDE {for x in 0..SIDE {
        let color=pixel(&v,x,y,false);
        if color!=pixel(&v,x,y,true){return false;}
        if color!=BG {count+=1;}
        put(x,y,color);
    }}
    count==1154
}

// Fixed-point yaw and tilt; positive camera depth for the entire bounded cube.
// Negative reciprocal depth is affine in screen space, unlike camera-space Z.
const ROT: [(i64,i64);8] = [(16,0),(11,11),(0,16),(-11,11),(-16,0),(-11,-11),(0,-16),(11,-11)];
pub const SPIN_FRAMES: usize = ROT.len();
fn perspective((x,y,z):(i64,i64,i64),phase:usize)->Vertex {
    let (c,s)=ROT[phase];
    let rx=x*c+z*s;
    let rz=z*c-x*s;
    let cy=(240*y-5*rz)/16;
    let depth=64+(15*rz+80*y)/16;
    Vertex{x:64+88*rx/depth,y:64+88*cy/depth,z:-(1i64<<24)/depth}
}
// Precompute triangle geometry once per perspective frame. Reject pixels
// outside the triangle's bounding box before evaluating its edge functions.
#[derive(Clone,Copy)]
struct Triangle { a:Vertex,b:Vertex,c:Vertex,color:u32,area:i64,sign:i64,min_x:i64,max_x:i64,min_y:i64,max_y:i64 }
impl Triangle {
    fn new(a:Vertex,b:Vertex,c:Vertex,color:u32)->Self {
        let area=edge(a,b,c.x,c.y);
        Self{a,b,c,color,area:area.abs(),sign:if area<0{-1}else{1},min_x:a.x.min(b.x).min(c.x),max_x:a.x.max(b.x).max(c.x),min_y:a.y.min(b.y).min(c.y),max_y:a.y.max(b.y).max(c.y)}
    }
    fn sample(&self,x:i64,y:i64)->Option<(i64,i64,u32)> {
        if self.area==0||x<self.min_x||x>self.max_x||y<self.min_y||y>self.max_y{return None;}
        let wa=self.sign*edge(self.b,self.c,x,y);let wb=self.sign*edge(self.c,self.a,x,y);let wc=self.sign*edge(self.a,self.b,x,y);
        if wa<0||wb<0||wc<0{return None;}
        Some((wa*self.a.z+wb*self.b.z+wc*self.c.z,self.area,self.color))
    }
}
fn triangles(v:&[Vertex;8])->[Triangle;12] {
    core::array::from_fn(|t|{
        let (f,color)=FACES[t/2];let (a,b,c)=if t%2==0{(f[0],f[1],f[2])}else{(f[0],f[2],f[3])};
        Triangle::new(v[a],v[b],v[c],color)
    })
}
fn bounded_pixel(ts:&[Triangle;12],x:u32,y:u32)->u32 {
    let (x,y)=(i64::from(x)*2+1,i64::from(y)*2+1);
    let mut best:Option<(i64,i64,u32)>=None;
    for t in ts {if let Some((n,d,color))=t.sample(x,y){
        if best.is_none_or(|(bn,bd,bc)| n*bd<bn*d || (n*bd==bn*d && color<bc)){best=Some((n,d,color));}
    }}
    best.map_or(BG,|(_,_,c)|c)
}
pub fn render_spin(phase:usize,mut put:impl FnMut(u32,u32,u32))->Option<u32> {
    if phase>=SPIN_FRAMES{return None;}
    let v=CUBE.map(|xyz|perspective(xyz,phase));
    let ts=triangles(&v);
    let mut hash=2166136261u32;
    for y in 0..SIDE {for x in 0..SIDE {
        let color=bounded_pixel(&ts,x,y);
        for byte in [(color>>16) as u8,(color>>8) as u8,color as u8] {
            hash=(hash^u32::from(byte)).wrapping_mul(16777619);
        }
        put(x,y,color);
    }}
    Some(hash)
}

// High-resolution live scene only. Keep the 64x64 benchmark unchanged.
pub const LIVE_SIDE:u32=256;
pub const LIVE_FPS:u64=32;
const LIVE_ROT:[(i64,i64);32]=[(1024,0),(1004,200),(946,392),(851,569),(724,724),(569,851),(392,946),(200,1004),(0,1024),(-200,1004),(-392,946),(-569,851),(-724,724),(-851,569),(-946,392),(-1004,200),(-1024,0),(-1004,-200),(-946,-392),(-851,-569),(-724,-724),(-569,-851),(-392,-946),(-200,-1004),(0,-1024),(200,-1004),(392,-946),(569,-851),(724,-724),(851,-569),(946,-392),(1004,-200)];
pub const LIVE_FRAMES:usize=LIVE_ROT.len();
fn live_project((x,y,z):(i64,i64,i64),phase:usize)->Vertex {
    let (c,s)=LIVE_ROT[phase];
    let rx=x*c+z*s;
    let rz=z*c-x*s;
    let cy=(15360*y-5*rz)/16;
    let depth=4096+(15*rz+5120*y)/16;
    Vertex{x:256+352*rx/depth,y:256+352*cy/depth,z:-(1i64<<30)/depth}
}
pub fn render_live(phase:usize,mut put:impl FnMut(u32,u32,u32))->bool {
    if phase>=LIVE_FRAMES{return false;}
    let v=CUBE.map(|xyz|live_project(xyz,phase));
    let ts=triangles(&v);
    for y in 0..LIVE_SIDE {for x in 0..LIVE_SIDE {
        put(x,y,bounded_pixel(&ts,x,y));
    }}
    true
}

// Procedural 8x8 checker texture, perspective-correct UV and fixed directional
// diffuse light in yaw space. No new allocations or external texture data.
const NORMALS:[(i64,i64,i64);6]=[(0,0,-1),(0,0,1),(0,-1,0),(0,1,0),(-1,0,0),(1,0,0)];
fn illumination(face:usize,phase:usize)->i64 {
    let (x,y,z)=NORMALS[face];let (c,s)=LIVE_ROT[phase];
    let nx=x*c+z*s;let nz=z*c-x*s;
    96+(-nx-1024*y-2*nz).max(0)*144/3072
}
fn material_pixel(ts:&[Triangle;12],lights:&[i64;6],x:u32,y:u32)->u32 {
    let (x,y)=(i64::from(x)*2+1,i64::from(y)*2+1);
    let mut best:Option<(i64,i64,u32,usize)>=None;
    for (i,t) in ts.iter().enumerate(){if let Some((n,d,color))=t.sample(x,y){
        if best.is_none_or(|(bn,bd,bc,_)|n*bd<bn*d||(n*bd==bn*d&&color<bc)){best=Some((n,d,color,i));}
    }}
    let Some((_,_,color,i))=best else{return BG;};
    let t=&ts[i];
    let a=t.sign*edge(t.b,t.c,x,y)*(-t.a.z);
    let b=t.sign*edge(t.c,t.a,x,y)*(-t.b.z);
    let c=t.sign*edge(t.a,t.b,x,y)*(-t.c.z);
    let sum=a+b+c;if sum<=0{return BG;}
    // Face corners have UV (0,0), (1,0), (1,1), (0,1).
    let (u,v)=if i%2==0{(b+c,c)}else{(b,b+c)};
    let tile_x=(8*u/sum).min(7);let tile_y=(8*v/sum).min(7);
    let tex=if (tile_x+tile_y)%2==0{256}else{128};
    let gain=lights[i/2]*tex;
    let channel=|shift:u32| -> u32 {(((color>>shift)&255) as i64*gain/65536) as u32};
    (channel(16)<<16)|(channel(8)<<8)|channel(0)
}
pub fn render_material(phase:usize,mut put:impl FnMut(u32,u32,u32))->bool {
    if phase>=LIVE_FRAMES{return false;}
    let v=CUBE.map(|xyz|live_project(xyz,phase));let ts=triangles(&v);
    let lights:[i64;6]=core::array::from_fn(|i|illumination(i,phase));
    for y in 0..LIVE_SIDE {for x in 0..LIVE_SIDE {put(x,y,material_pixel(&ts,&lights,x,y));}}
    true
}

// Bounded binary asset format: ZM01, vertex/triangle counts, xyz bytes
// biased by one, then three vertex indices and RGB tint per triangle.
// ZT01 stores width, height, and tightly packed RGB24 texels.
const MODEL_BYTES:&[u8]=include_bytes!("../apps/assets/pyramid.zm");
const TEXTURE_BYTES:&[u8]=include_bytes!("../apps/assets/pyramid.zt");
struct Mesh<'a>{vertices:&'a[u8],faces:&'a[u8]}
impl<'a> Mesh<'a>{
    fn parse(data:&'a[u8])->Option<Self>{
        if data.get(..4)?!=b"ZM01"{return None;}
        let n=usize::from(*data.get(4)?);let t=usize::from(*data.get(5)?);
        if !(3..=16).contains(&n)||!(1..=24).contains(&t)||data.len()!=6+3*n+6*t{return None;}
        let (vertices,faces)=data[6..].split_at(3*n);
        if vertices.iter().any(|&v|v>2){return None;}
        for f in faces.chunks_exact(6){
            if f[..3].iter().any(|&i|usize::from(i)>=n)||f[0]==f[1]||f[1]==f[2]||f[0]==f[2]{return None;}
            let p=|i:u8|{let a=usize::from(i)*3;[i64::from(vertices[a]),i64::from(vertices[a+1]),i64::from(vertices[a+2])]};
            let (a,b,c)=(p(f[0]),p(f[1]),p(f[2]));
            let u=core::array::from_fn::<_,3,_>(|i|b[i]-a[i]);let v=core::array::from_fn::<_,3,_>(|i|c[i]-a[i]);
            if u[0]*v[1]==u[1]*v[0]&&u[0]*v[2]==u[2]*v[0]&&u[1]*v[2]==u[2]*v[1]{return None;}
        }
        Some(Self{vertices,faces})
    }
    fn vertex(&self,i:u8)->(i64,i64,i64){let a=usize::from(i)*3;(i64::from(self.vertices[a])-1,i64::from(self.vertices[a+1])-1,i64::from(self.vertices[a+2])-1)}
}
struct Texture<'a>{w:usize,h:usize,pixels:&'a[u8]}
impl<'a> Texture<'a>{
    fn parse(data:&'a[u8])->Option<Self>{
        if data.get(..4)?!=b"ZT01"{return None;}
        let w=usize::from(*data.get(4)?);let h=usize::from(*data.get(5)?);
        if !(1..=32).contains(&w)||!(1..=32).contains(&h)||data.len()!=6+3*w*h{return None;}
        Some(Self{w,h,pixels:&data[6..]})
    }
    fn sample(&self,u:i64,v:i64,sum:i64)->u32{
        let x=(u*self.w as i64/sum).min(self.w as i64-1) as usize;
        let y=(v*self.h as i64/sum).min(self.h as i64-1) as usize;
        let i=3*(y*self.w+x);(u32::from(self.pixels[i])<<16)|(u32::from(self.pixels[i+1])<<8)|u32::from(self.pixels[i+2])
    }
}
pub fn asset_self_test()->bool{
    if Mesh::parse(MODEL_BYTES).is_none()||Texture::parse(TEXTURE_BYTES).is_none(){return false;}
    for i in 0..MODEL_BYTES.len(){if Mesh::parse(&MODEL_BYTES[..i]).is_some(){return false;}}
    for i in 0..TEXTURE_BYTES.len(){if Texture::parse(&TEXTURE_BYTES[..i]).is_some(){return false;}}
    let mut bad=[0u8;57];
    if MODEL_BYTES.len()!=bad.len(){return false;}bad.copy_from_slice(MODEL_BYTES);
    bad[21]=255;if Mesh::parse(&bad).is_some(){return false;}
    bad.copy_from_slice(MODEL_BYTES);bad[22]=bad[21];if Mesh::parse(&bad).is_some(){return false;}
    let mut invalid=[0u8;54];if TEXTURE_BYTES.len()!=invalid.len(){return false;}invalid.copy_from_slice(TEXTURE_BYTES);invalid[4]=0;
    Texture::parse(&invalid).is_none()
}
pub fn render_asset(phase:usize,mut put:impl FnMut(u32,u32,u32))->bool{
    if phase>=LIVE_FRAMES{return false;}
    let (Some(mesh),Some(texture))=(Mesh::parse(MODEL_BYTES),Texture::parse(TEXTURE_BYTES)) else{return false;};
    let mut ts:[Option<Triangle>;24]=[None;24];
    for (i,f) in mesh.faces.chunks_exact(6).enumerate(){
        let tint=(u32::from(f[3])<<16)|(u32::from(f[4])<<8)|u32::from(f[5]);
        ts[i]=Some(Triangle::new(live_project(mesh.vertex(f[0]),phase),live_project(mesh.vertex(f[1]),phase),live_project(mesh.vertex(f[2]),phase),tint));
    }
    for y in 0..LIVE_SIDE{for x in 0..LIVE_SIDE{
        let (px,py)=(i64::from(x)*2+1,i64::from(y)*2+1);
        let mut best:Option<(i64,i64,u32,&Triangle)>=None;
        for t in ts.iter().flatten(){if let Some((n,d,c))=t.sample(px,py){
            if best.is_none_or(|(bn,bd,bc,_)|n*bd<bn*d||(n*bd==bn*d&&c<bc)){best=Some((n,d,c,t));}
        }}
        let color=if let Some((_,_,tint,t))=best{
            let a=t.sign*edge(t.b,t.c,px,py)*(-t.a.z);
            let b=t.sign*edge(t.c,t.a,px,py)*(-t.b.z);
            let c=t.sign*edge(t.a,t.b,px,py)*(-t.c.z);
            let sum=a+b+c;
            if sum<=0{return false;}
            let tex=texture.sample(b,c,sum);
            let channel=|s:u32|((tex>>s)&255)*((tint>>s)&255)/255;
            (channel(16)<<16)|(channel(8)<<8)|channel(0)
        }else{BG};
        put(x,y,color);
    }}
    true
}
