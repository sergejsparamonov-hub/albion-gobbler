//! Photon UDP packet parser + Protocol18 value decoder.
//! Ported from the open-source StatisticsAnalysisTool (GPLv3) PhotonPackageParser / Protocol18.

use std::collections::HashMap;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Null,
    Bool(bool),
    Int(i64),
    Float(f64),
    Str(String),
    /// Number arrays (container slots, mail ids, time stamps).
    Ints(Vec<i64>),
    /// String arrays (mail subjects and types).
    Strs(Vec<String>),
    /// Byte arrays (guids).
    Bytes(Vec<u8>),
    Other,
}

impl Value {
    pub fn as_i64(&self) -> Option<i64> {
        match self {
            Value::Int(v) => Some(*v),
            _ => None,
        }
    }
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Value::Str(s) => Some(s),
            _ => None,
        }
    }
    pub fn as_ints(&self) -> Option<&[i64]> {
        match self {
            Value::Ints(v) => Some(v),
            _ => None,
        }
    }
    pub fn as_strs(&self) -> Option<&[String]> {
        match self {
            Value::Strs(v) => Some(v),
            _ => None,
        }
    }
    /// A guid (16 bytes) as lower-case hex.
    pub fn as_guid(&self) -> Option<String> {
        match self {
            Value::Bytes(b) if b.len() == 16 => Some(b.iter().map(|x| format!("{x:02x}")).collect()),
            _ => None,
        }
    }
}

pub type Params = HashMap<u8, Value>;

#[derive(Debug)]
pub enum Message {
    Request { code: i64, params: Params },
    Response { code: i64, params: Params },
    Event { code: i64, params: Params },
}

type R<T> = Result<T, ()>;

struct Reader<'a> {
    d: &'a [u8],
    p: usize,
}

impl<'a> Reader<'a> {
    fn byte(&mut self) -> R<u8> {
        let b = *self.d.get(self.p).ok_or(())?;
        self.p += 1;
        Ok(b)
    }
    fn take(&mut self, n: usize) -> R<&'a [u8]> {
        let end = self.p.checked_add(n).ok_or(())?;
        let s = self.d.get(self.p..end).ok_or(())?;
        self.p = end;
        Ok(s)
    }
    fn u16(&mut self) -> R<u16> {
        let s = self.take(2)?;
        Ok(u16::from_le_bytes([s[0], s[1]]))
    }
    fn uvar32(&mut self) -> R<u32> {
        let mut v = 0u32;
        let mut shift = 0;
        while shift != 35 {
            let c = self.byte()?;
            v |= ((c & 0x7F) as u32) << shift;
            shift += 7;
            if c & 0x80 == 0 {
                return Ok(v);
            }
        }
        Ok(v)
    }
    fn uvar64(&mut self) -> R<u64> {
        let mut v = 0u64;
        let mut shift = 0;
        while shift != 70 {
            let c = self.byte()?;
            v |= ((c & 0x7F) as u64) << shift;
            shift += 7;
            if c & 0x80 == 0 {
                return Ok(v);
            }
        }
        Ok(v)
    }
    fn len(&mut self) -> R<usize> {
        let n = self.uvar32()? as usize;
        if n > 1 << 24 {
            return Err(());
        }
        Ok(n)
    }
}

fn zz32(v: u32) -> i64 {
    ((v >> 1) as i32 ^ -((v & 1) as i32)) as i64
}
fn zz64(v: u64) -> i64 {
    ((v >> 1) as i64) ^ -((v & 1) as i64)
}

const T_UNKNOWN: u8 = 0;
const T_DICT: u8 = 20;
const T_ARRAY: u8 = 64;

fn read_value(r: &mut Reader, depth: u32) -> R<Value> {
    let code = r.byte()?;
    read_typed(r, code, depth)
}

fn read_typed(r: &mut Reader, code: u8, depth: u32) -> R<Value> {
    if depth > 32 {
        return Err(());
    }
    let d = depth + 1;
    if (128..=228).contains(&code) {
        let n = r.len()?;
        r.take(n)?;
        return Ok(Value::Other);
    }
    Ok(match code {
        2 => Value::Bool(r.byte()? != 0),
        3 => Value::Int(r.byte()? as i64),
        4 => Value::Int(r.u16()? as i16 as i64),
        5 => {
            let s = r.take(4)?;
            Value::Float(f32::from_le_bytes([s[0], s[1], s[2], s[3]]) as f64)
        }
        6 => {
            let s = r.take(8)?;
            Value::Float(f64::from_le_bytes(s.try_into().map_err(|_| ())?))
        }
        7 => {
            let n = r.len()?;
            Value::Str(String::from_utf8_lossy(r.take(n)?).into_owned())
        }
        8 => Value::Null,
        9 => Value::Int(zz32(r.uvar32()?)),
        10 => Value::Int(zz64(r.uvar64()?)),
        11 => Value::Int(r.byte()? as i64),
        12 => Value::Int(-(r.byte()? as i64)),
        13 => Value::Int(r.u16()? as i64),
        14 => Value::Int(-(r.u16()? as i64)),
        15 => Value::Int(r.byte()? as i64),
        16 => Value::Int(-(r.byte()? as i64)),
        17 => Value::Int(r.u16()? as i64),
        18 => Value::Int(-(r.u16()? as i64)),
        19 => {
            r.byte()?;
            let n = r.len()?;
            r.take(n)?;
            Value::Other
        }
        20 => {
            let (k, v) = read_dict_header(r, true)?;
            read_dict_elements(r, k, v, d)?;
            Value::Other
        }
        21 => {
            let n = r.len()?;
            for _ in 0..n {
                read_value(r, d)?;
                read_value(r, d)?;
            }
            Value::Other
        }
        23 | 64 => {
            let n = r.len()?;
            for _ in 0..n {
                read_value(r, d)?;
            }
            Value::Other
        }
        24 => {
            r.byte()?;
            read_params(r, d)?;
            Value::Other
        }
        25 => {
            r.byte()?;
            r.u16()?;
            read_value(r, d)?;
            read_params(r, d)?;
            Value::Other
        }
        26 => {
            r.byte()?;
            read_params(r, d)?;
            Value::Other
        }
        27 => Value::Bool(false),
        28 => Value::Bool(true),
        29..=31 | 34 => Value::Int(0),
        32 | 33 => Value::Float(0.0),
        66 => {
            let n = r.len()?;
            r.take(n.div_ceil(8))?;
            Value::Other
        }
        67 => {
            let n = r.len()?;
            Value::Bytes(r.take(n)?.to_vec())
        }
        68 => {
            let n = r.len()?;
            let raw = r.take(n.checked_mul(2).ok_or(())?)?;
            Value::Ints((0..n).map(|i| i16::from_le_bytes([raw[2 * i], raw[2 * i + 1]]) as i64).collect())
        }
        69 => {
            let n = r.len()?;
            r.take(n.checked_mul(4).ok_or(())?)?;
            Value::Other
        }
        70 => {
            let n = r.len()?;
            r.take(n.checked_mul(8).ok_or(())?)?;
            Value::Other
        }
        71 => {
            let n = r.len()?;
            let mut v = Vec::with_capacity(n.min(1024));
            for _ in 0..n {
                let l = r.len()?;
                v.push(String::from_utf8_lossy(r.take(l)?).into_owned());
            }
            Value::Strs(v)
        }
        73 => {
            let n = r.len()?;
            let mut v = Vec::with_capacity(n.min(1024));
            for _ in 0..n {
                v.push(zz32(r.uvar32()?));
            }
            Value::Ints(v)
        }
        74 => {
            let n = r.len()?;
            let mut v = Vec::with_capacity(n.min(1024));
            for _ in 0..n {
                v.push(zz64(r.uvar64()?));
            }
            Value::Ints(v)
        }
        83 => {
            let n = r.len()?;
            r.byte()?;
            for _ in 0..n {
                let l = r.len()?;
                r.take(l)?;
            }
            Value::Other
        }
        84 => {
            let (k, v) = read_dict_header(r, true)?;
            let n = r.len()?;
            for _ in 0..n {
                read_dict_elements(r, k, v, d)?;
            }
            Value::Other
        }
        85 => {
            let n = r.len()?;
            for _ in 0..n {
                let m = r.len()?;
                for _ in 0..m {
                    read_value(r, d)?;
                    read_value(r, d)?;
                }
            }
            Value::Other
        }
        _ => return Err(()),
    })
}

/// Reads the key/value type codes of a dictionary (and nested schema bytes).
fn read_dict_header(r: &mut Reader, top: bool) -> R<(u8, u8)> {
    let k = r.byte()?;
    let mut v = r.byte()?;
    match v {
        T_DICT => {
            read_dict_header(r, false)?;
        }
        T_ARRAY => {
            let mut c = r.byte()?;
            while c == T_ARRAY {
                c = r.byte()?;
            }
            if top {
                v = T_UNKNOWN;
            }
        }
        _ => {}
    }
    Ok((k, v))
}

fn read_dict_elements(r: &mut Reader, k: u8, v: u8, depth: u32) -> R<()> {
    let n = r.len()?;
    for _ in 0..n {
        if k == T_UNKNOWN { read_value(r, depth)?; } else { read_typed(r, k, depth)?; }
        if v == T_UNKNOWN { read_value(r, depth)?; } else { read_typed(r, v, depth)?; }
    }
    Ok(())
}

fn read_params(r: &mut Reader, depth: u32) -> R<Params> {
    let n = r.byte()? as usize;
    let mut m = HashMap::with_capacity(n);
    for _ in 0..n {
        let key = r.byte()?;
        let code = r.byte()?;
        m.insert(key, read_typed(r, code, depth)?);
    }
    Ok(m)
}

fn code_of(params: &Params, key: u8) -> Option<i64> {
    params.get(&key).and_then(Value::as_i64)
}

struct Assembly {
    data: Vec<u8>,
    got: Vec<bool>,
    left: usize,
    last: Instant,
}

/// Feeds raw UDP payloads in, calls `on_message` for each decoded Photon message.
pub struct PhotonParser {
    fragments: HashMap<(i16, i32, u8, i32), Assembly>,
    last_cleanup: Instant,
}

impl Default for PhotonParser {
    fn default() -> Self {
        Self { fragments: HashMap::new(), last_cleanup: Instant::now() }
    }
}

fn be_i32(d: &[u8], o: usize) -> Option<i32> {
    Some(i32::from_be_bytes(d.get(o..o + 4)?.try_into().ok()?))
}

impl PhotonParser {
    pub fn receive(&mut self, payload: &[u8], on_message: &mut dyn FnMut(Message)) {
        self.cleanup();
        let mut off = 0;
        while off < payload.len() {
            let rest = &payload[off..];
            let Some(len) = packet_len(rest) else { return };
            self.single(&rest[..len], on_message);
            off += len;
        }
    }

    fn cleanup(&mut self) {
        if self.last_cleanup.elapsed() > Duration::from_secs(1) {
            self.last_cleanup = Instant::now();
            self.fragments.retain(|_, a| a.last.elapsed() < Duration::from_secs(15));
        }
    }

    fn single(&mut self, p: &[u8], on_message: &mut dyn FnMut(Message)) {
        if p.len() < 12 {
            return;
        }
        let peer = i16::from_be_bytes([p[0], p[1]]);
        let flags = p[2];
        let count = p[3];
        let Some(challenge) = be_i32(p, 8) else { return };
        if flags == 1 {
            return; // encrypted: unsupported
        }
        let mut off = 12;
        if flags == 0xCC {
            off += 4; // CRC (not verified)
        }
        for _ in 0..count {
            if !self.command(p, &mut off, peer, challenge, on_message) {
                return;
            }
        }
    }

    fn command(&mut self, s: &[u8], off: &mut usize, peer: i16, challenge: i32, on_message: &mut dyn FnMut(Message)) -> bool {
        let start = *off;
        if start + 12 > s.len() {
            return false;
        }
        let ctype = s[start];
        let channel = s[start + 1];
        let Some(clen) = be_i32(s, start + 4) else { return false };
        if clen < 12 || clen as usize > s.len() - start {
            return false;
        }
        let end = start + clen as usize;
        let mut pstart = start + 12;
        let mut plen = clen as usize - 12;
        match ctype {
            7 => {
                if plen < 4 {
                    return false;
                }
                pstart += 4;
                plen -= 4;
                reliable(&s[pstart..pstart + plen], on_message);
            }
            6 => reliable(&s[pstart..pstart + plen], on_message),
            8 => self.fragment(&s[pstart..pstart + plen], peer, challenge, channel, on_message),
            _ => {}
        }
        *off = end;
        true
    }

    fn fragment(&mut self, d: &[u8], peer: i16, challenge: i32, channel: u8, on_message: &mut dyn FnMut(Message)) {
        if d.len() <= 20 {
            return;
        }
        let (Some(seq), Some(count), Some(num), Some(total), Some(foff)) =
            (be_i32(d, 0), be_i32(d, 4), be_i32(d, 8), be_i32(d, 12), be_i32(d, 16))
        else {
            return;
        };
        let body = &d[20..];
        if total <= 0 || total > 16 << 20 || count <= 0 || count > 16384 || num < 0 || num >= count
            || foff < 0 || foff > total || body.len() > (total - foff) as usize
        {
            return;
        }
        let key = (peer, challenge, channel, seq);
        if self.fragments.len() > 256 {
            self.fragments.clear();
        }
        let a = self.fragments.entry(key).or_insert_with(|| Assembly {
            data: vec![0; total as usize],
            got: vec![false; count as usize],
            left: count as usize,
            last: Instant::now(),
        });
        if a.data.len() != total as usize || a.got.len() != count as usize {
            self.fragments.remove(&key);
            return;
        }
        a.last = Instant::now();
        if !a.got[num as usize] {
            a.got[num as usize] = true;
            a.left -= 1;
            a.data[foff as usize..foff as usize + body.len()].copy_from_slice(body);
        }
        if a.left == 0 {
            let done = self.fragments.remove(&key).unwrap();
            reliable(&done.data, on_message);
        }
    }
}

fn packet_len(p: &[u8]) -> Option<usize> {
    if p.len() < 12 {
        return None;
    }
    if p[2] == 1 {
        return Some(p.len());
    }
    let mut off = 12;
    if p[2] == 0xCC {
        off += 4;
    }
    if off > p.len() {
        return None;
    }
    for _ in 0..p[3] {
        if off + 12 > p.len() {
            return None;
        }
        let l = be_i32(p, off + 4)?;
        if l < 12 || l as usize > p.len() - off {
            return None;
        }
        off += l as usize;
    }
    Some(off)
}

/// Decodes a "send reliable" payload: [signature][message type][protocol18 body].
fn reliable(d: &[u8], on_message: &mut dyn FnMut(Message)) {
    if d.len() < 2 {
        return;
    }
    let mtype = d[1];
    let mut r = Reader { d: &d[2..], p: 0 };
    let res: R<()> = (|| {
        match mtype {
            2 => {
                r.byte()?;
                let params = read_params(&mut r, 0)?;
                if let Some(code) = code_of(&params, 253) {
                    on_message(Message::Request { code, params });
                }
            }
            3 => {
                r.byte()?;
                r.u16()?;
                read_value(&mut r, 0)?; // debug message
                let params = read_params(&mut r, 0)?;
                if let Some(code) = code_of(&params, 253) {
                    on_message(Message::Response { code, params });
                }
            }
            4 => {
                r.byte()?;
                let params = read_params(&mut r, 0)?;
                if let Some(code) = code_of(&params, 252) {
                    on_message(Message::Event { code, params });
                }
            }
            _ => {}
        }
        Ok(())
    })();
    let _ = res;
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Builds a Photon packet with one reliable command carrying an event message.
    fn event_packet(body: &[u8]) -> Vec<u8> {
        let mut msg = vec![0xF3, 4];
        msg.extend_from_slice(body);
        let mut cmd = vec![6, 0, 0, 0];
        cmd.extend_from_slice(&((12 + msg.len()) as i32).to_be_bytes());
        cmd.extend_from_slice(&0i32.to_be_bytes());
        cmd.extend_from_slice(&msg);
        let mut p = vec![0, 1, 0, 1, 0, 0, 0, 0, 0, 0, 0, 7];
        p.extend_from_slice(&cmd);
        p
    }

    #[test]
    fn decodes_update_money_event() {
        // event code 71, params: {1: long 884995625105 (compressed long), 252: short 81}
        let silver: i64 = 884_995_625_105;
        let mut zz = ((silver << 1) ^ (silver >> 63)) as u64;
        let mut enc = vec![];
        loop {
            let b = (zz & 0x7F) as u8;
            zz >>= 7;
            if zz == 0 { enc.push(b); break; }
            enc.push(b | 0x80);
        }
        let mut body = vec![71, 2];
        body.extend_from_slice(&[1, 10]);
        body.extend_from_slice(&enc);
        body.extend_from_slice(&[252, 4, 81, 0]);
        let mut got = vec![];
        PhotonParser::default().receive(&event_packet(&body), &mut |m| got.push(m));
        assert_eq!(got.len(), 1);
        let Message::Event { code, params } = &got[0] else { panic!() };
        assert_eq!(*code, 81);
        assert_eq!(params[&1].as_i64(), Some(silver));
    }

    #[test]
    fn decodes_string_and_negative_ints() {
        let mut body = vec![0, 3];
        body.extend_from_slice(&[2, 7, 3, b'B', b'o', b'b']);
        body.extend_from_slice(&[3, 12, 5]); // Int1Negative 5
        body.extend_from_slice(&[252, 3, 9]);
        let mut got = vec![];
        PhotonParser::default().receive(&event_packet(&body), &mut |m| got.push(m));
        let Message::Event { code, params } = &got[0] else { panic!() };
        assert_eq!(*code, 9);
        assert_eq!(params[&2].as_str(), Some("Bob"));
        assert_eq!(params[&3].as_i64(), Some(-5));
    }

    #[test]
    fn garbage_does_not_panic() {
        let mut p = PhotonParser::default();
        for n in 0..64u8 {
            let data: Vec<u8> = (0..n).map(|i| i.wrapping_mul(37).wrapping_add(n)).collect();
            p.receive(&data, &mut |_| {});
        }
    }
}
