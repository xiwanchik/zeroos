//! BSP-only decoded input pipeline. Hardware IRQs only enqueue raw bytes.
use crate::{keyboard,mouse,serial};
const CAPACITY:usize=64;
#[derive(Clone,Copy,PartialEq,Eq)]
pub(crate) enum Event {Key(u8,bool),Pointer(mouse::Packet)}
struct Queue {data:[Option<Event>;CAPACITY],head:usize,len:usize}
impl Queue {
    const fn new()->Self {Self{data:[None;CAPACITY],head:0,len:0}}
    fn push(&mut self,event:Event)->bool {
        if self.len==CAPACITY {return false;}
        self.data[(self.head+self.len)%CAPACITY]=Some(event);
        self.len+=1;
        true
    }
    fn pop(&mut self)->Option<Event> {
        if self.len==0 {return None;}
        let value=self.data[self.head].take();
        self.head=(self.head+1)%CAPACITY;
        self.len-=1;
        value
    }
    fn clear(&mut self) {*self=Self::new();}
}
pub(crate) struct Input {
    queue:Queue, keys:keyboard::Decoder, mouse:mouse::Decoder,
    key_reported:bool,mouse_reported:bool,
    key_count:u64,mouse_count:u64,
}
impl Input {
    pub(crate) const fn new()->Self {
        Self{queue:Queue::new(),keys:keyboard::Decoder::new(),mouse:mouse::Decoder::new(),
            key_reported:false,mouse_reported:false,key_count:0,mouse_count:0}
    }
    fn enqueue(&mut self,event:Event) {
        if !self.queue.push(event) {serial::line("INPUT_QUEUE_SELF_TEST_FAILED");crate::halt();}
    }
    fn feed(&mut self,raw:keyboard::Raw,mouse_ready:bool) {
        match raw {
            keyboard::Raw::Reset=>{
                self.queue.clear();
                self.keys=keyboard::Decoder::new();
                self.mouse.reset();
                self.enqueue(Event::Pointer(mouse::Packet{dx:0,dy:0,buttons:0}));
            },
            keyboard::Raw::Byte{aux:true,byte,valid}=>{
                if !valid {self.mouse.reset();}
                else if mouse_ready {if let Some(p)=self.mouse.feed(byte) {self.enqueue(Event::Pointer(p));}}
            },
            keyboard::Raw::Byte{aux:false,byte,valid}=>{
                if !valid {self.keys=keyboard::Decoder::new();}
                else if let Some(key)=self.keys.feed(byte) {self.enqueue(Event::Key(key,true));}
            },
        }
    }
    // Backpressure: do not consume a raw/serial byte without a free event slot.
    // At most 32 raw bytes and one serial byte per loop, leaving CPU time for tasks.
    pub(crate) fn pump(&mut self,ps2:bool,mouse_ready:bool)->bool {
        let mut active=self.queue.len!=0;
        if ps2 {
            for _ in 0..32 {
                if self.queue.len==CAPACITY {break;}
                let Some(raw)=keyboard::dequeue_byte() else {break;};
                active=true;
                self.feed(raw,mouse_ready);
            }
        }
        if self.queue.len<CAPACITY {
            if let Some(key)=serial::try_read() {
                self.enqueue(Event::Key(key,false));
                active=true;
            }
        }
        active
    }
    pub(crate) fn counts(&self)->(u64,u64) {(self.key_count,self.mouse_count)}
    pub(crate) fn next(&mut self)->Option<Event> {
        let event=self.queue.pop()?;
        match event {
            Event::Key(_,true)=>self.key_count=self.key_count.saturating_add(1),
            Event::Pointer(p) if p.dx!=0 || p.dy!=0=>self.mouse_count=self.mouse_count.saturating_add(1),
            _=>{},
        }
        match event {
            Event::Key(_,true) if !self.key_reported=>{
                self.key_reported=true;
                serial::line("");serial::line("ZEROOS_P2_INPUT_KEY_OK");
            },
            Event::Pointer(_) if !self.mouse_reported=>{
                self.mouse_reported=true;
                serial::line("");serial::line("ZEROOS_P2_INPUT_MOUSE_OK");
            },
            _=>{},
        }
        Some(event)
    }
}
pub(crate) fn self_test()->bool {
    let mut q=Queue::new();
    for i in 0..CAPACITY {if !q.push(Event::Key(i as u8,true)) {return false;}}
    if q.push(Event::Key(255,false)) {return false;}
    for i in 0..32 {if q.pop()!=Some(Event::Key(i as u8,true)) {return false;}}
    for i in 64..96 {if !q.push(Event::Key(i as u8,false)) {return false;}}
    for i in 32..96 {if q.pop()!=Some(Event::Key(i as u8,i<64)) {return false;}}
    if q.pop().is_some() {return false;}
    let mut x=Input::new();
    let raw=|aux,byte|keyboard::Raw::Byte{aux,byte,valid:true};
    x.feed(raw(true,8),true);x.feed(raw(false,0x23),true);
    x.feed(raw(true,5),true);x.feed(raw(true,0),true);
    x.feed(raw(false,0x12),true);
    if x.queue.pop()!=Some(Event::Key(b'h',true))
        || x.queue.pop()!=Some(Event::Pointer(mouse::Packet{dx:5,dy:0,buttons:0}))
        || x.queue.pop()!=Some(Event::Key(b'e',true)) {return false;}
    x.feed(raw(false,0x2a),true);x.feed(raw(true,8),true);x.feed(raw(false,0x12),true);
    x.feed(keyboard::Raw::Reset,true);
    x.feed(raw(false,0x12),true);x.feed(raw(true,0),true);
    x.enqueue(Event::Key(b's',false));
    if x.queue.pop()!=Some(Event::Pointer(mouse::Packet{dx:0,dy:0,buttons:0}))
        || x.queue.pop()!=Some(Event::Key(b'e',true))
        || x.queue.pop()!=Some(Event::Key(b's',false)) || x.queue.pop().is_some() {return false;}
    serial::line("ZEROOS_P2_INPUT_QUEUE_SELF_TEST_OK");
    true
}
