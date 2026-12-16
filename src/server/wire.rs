//! The server's side of the connection: what it sends ([`Out`]), the stdio
//! transport that reads and writes it, and the `initialize` handshake.
//!
//! Bytes from the client become [`Message`]s here and nowhere else. The
//! reader takes a frame by its `Content-Length`, so the input is at the next
//! frame whatever the body holds, and one bad body fails one message: a
//! lone UTF-16 surrogate escape is read as U+FFFD at the same position, and
//! a body that is still no message is answered with an error
//! ([`Out::Rejected`]).
//!
//! A request's result goes out as JSON text ([`encode`]), never as a
//! `serde_json::Value`: a large answer (25,000 document symbols are 5.5 MB
//! of JSON) would otherwise exist three times at once, as the Rust values,
//! the `Value` tree and the text, and the allocator keeps the pages of the
//! largest answer seen. The bytes are the ones lsp-server's
//! `Message::write` writes for the same `Response`: [`encode`] orders
//! object members as `serde_json::Map` does, and [`Out::write`] frames the
//! text as `Message::write` does.
//!
//! What the server sends goes through one channel to one writer thread, in
//! the order sent, so a response never passes a notification sent before
//! it. A host that reads in the same thread (`Embedded`, the tests) gets
//! [`Message`]s from an [`Outbox`]: a raw result is parsed back into a
//! `Value` there.

use crossbeam_channel::{Receiver, Sender, unbounded};
use lsp_server::{ErrorCode, Message, RequestId, Response};
use serde::Serialize;
use serde::ser::{self, Serializer};
use serde_json::{Result, Value};
use std::borrow::Cow;
#[cfg(not(target_arch = "wasm32"))]
use std::io::{self, BufRead, Read as _, Write};

/// Something the server sends.
#[derive(Debug)]
pub(crate) enum Out {
    Message(Message),
    /// The answer to request `id`: its result, as JSON text ([`encode`]).
    Result {
        id: RequestId,
        json: String,
    },
    /// The answer to a frame that is no message: an error under a null id,
    /// which lsp-server's `Response` cannot hold. Only the reader of the
    /// stdio transport sends it.
    #[cfg(not(target_arch = "wasm32"))]
    Rejected {
        code: ErrorCode,
        message: String,
    },
}

impl Out {
    /// The message this is: a raw result is parsed back into a `Value`.
    /// None for [`Out::Rejected`], which no `Message` can hold.
    pub(super) fn into_message(self) -> Option<Message> {
        match self {
            Out::Message(m) => Some(m),
            Out::Result { id, json } => Some(
                match serde_json::from_str(&json) {
                    Ok(result) => Response {
                        id,
                        response_result: Ok(result),
                    },
                    Err(e) => Response::new_err(id, ErrorCode::InternalError as i32, e.to_string()),
                }
                .into(),
            ),
            #[cfg(not(target_arch = "wasm32"))]
            Out::Rejected { .. } => None,
        }
    }

    /// Write this as one LSP frame, byte for byte as `Message::write` writes
    /// the same message: `{"jsonrpc":"2.0","id":…,"result":…}`.
    #[cfg(not(target_arch = "wasm32"))]
    fn write(&self, w: &mut impl Write) -> io::Result<()> {
        match self {
            Out::Message(m) => m.write(w),
            Out::Result { id, json } => {
                let head = format!(
                    "{{\"jsonrpc\":\"2.0\",\"id\":{},\"result\":",
                    serde_json::to_string(id)?
                );
                write!(w, "Content-Length: {}\r\n\r\n", head.len() + json.len() + 1)?;
                w.write_all(head.as_bytes())?;
                w.write_all(json.as_bytes())?;
                w.write_all(b"}")?;
                w.flush()
            }
            Out::Rejected { code, message } => {
                let body = format!(
                    "{{\"jsonrpc\":\"2.0\",\"id\":null,\"error\":{{\"code\":{},\"message\":{}}}}}",
                    *code as i32,
                    serde_json::to_string(message)?
                );
                write!(w, "Content-Length: {}\r\n\r\n{body}", body.len())?;
                w.flush()
            }
        }
    }
}

/// Write everything sent on `outbox` to `w`, in order, until every sender
/// is gone or a write fails.
#[cfg(not(target_arch = "wasm32"))]
fn write_all(outbox: Receiver<Out>, w: &mut impl Write) -> io::Result<()> {
    outbox.into_iter().try_for_each(|out| out.write(w))
}

/// Read messages from `input` onto `inbox` until the input ends or `exit`
/// is read (nothing after `exit` is read). A frame that is no message is
/// answered on `out` ([`decode`]), and the next frame is read.
#[cfg(not(target_arch = "wasm32"))]
fn read(input: &mut impl BufRead, inbox: &Sender<Message>, out: &Sender<Out>) -> io::Result<()> {
    while let Some(body) = read_frame(input)? {
        match decode(body) {
            Ok(msg) => {
                let exit = matches!(&msg, Message::Notification(n) if n.method == EXIT);
                inbox.send(msg).map_err(io::Error::other)?;
                if exit {
                    break;
                }
            }
            Err(rejected) => out.send(rejected).map_err(io::Error::other)?,
        }
    }
    Ok(())
}

/// The body of the next frame: the header lines, then exactly
/// `Content-Length` bytes, whatever they hold. None at the end of the input.
/// The headers are read as lsp-server's `Message::read` reads them, and one
/// that cannot be read is an error: nothing says where the next frame starts.
#[cfg(not(target_arch = "wasm32"))]
fn read_frame(input: &mut impl BufRead) -> io::Result<Option<Vec<u8>>> {
    let invalid = |why: String| io::Error::new(io::ErrorKind::InvalidData, why);
    let mut len = None;
    let mut line = String::new();
    loop {
        line.clear();
        if input.read_line(&mut line)? == 0 {
            return Ok(None);
        }
        let Some(header) = line.strip_suffix("\r\n") else {
            return Err(invalid(format!("malformed header: {line:?}")));
        };
        if header.is_empty() {
            break;
        }
        let Some((name, value)) = header.split_once(": ") else {
            return Err(invalid(format!("malformed header: {header:?}")));
        };
        if name.eq_ignore_ascii_case("Content-Length") {
            len = Some(value.parse::<usize>().map_err(|e| invalid(e.to_string()))?);
        }
    }
    let len = len.ok_or_else(|| invalid("no Content-Length".into()))?;
    // Read as the bytes come: the length is the client's claim, not yet memory.
    let mut body = Vec::new();
    input.by_ref().take(len as u64).read_to_end(&mut body)?;
    if body.len() < len {
        return Err(io::ErrorKind::UnexpectedEof.into());
    }
    Ok(Some(body))
}

/// The message in a frame's `body`, or the error that answers it: a parse
/// error for a body that is no JSON, an invalid request for JSON that is no
/// message. A lone surrogate escape is repaired first, and only after the
/// body failed to decode, so a good body is read once.
#[cfg(not(target_arch = "wasm32"))]
fn decode(mut body: Vec<u8>) -> std::result::Result<Message, Out> {
    let mut failed = match serde_json::from_slice(&body) {
        Ok(msg) => return Ok(msg),
        Err(e) => e,
    };
    if replace_lone_surrogates(&mut body) {
        match serde_json::from_slice(&body) {
            Ok(msg) => return Ok(msg),
            Err(e) => failed = e,
        }
    }
    let code = match failed.classify() {
        serde_json::error::Category::Data => ErrorCode::InvalidRequest,
        _ => ErrorCode::ParseError,
    };
    Err(Out::Rejected {
        code,
        message: failed.to_string(),
    })
}

/// Replace each lone UTF-16 surrogate escape in the JSON text `body` (half
/// of a character outside the basic plane, which `JSON.stringify` writes as
/// `\ud83d`) with `\ufffd`. A strict reader refuses the lone half, and to
/// drop the message would leave the server's text behind the editor's. The
/// replacement has the same six bytes and is one UTF-16 unit, as the half
/// was, so every position after it is the one the client counts. A pair
/// stays, and so does `\\ud83d`, which is a backslash and text. Whether any
/// was replaced.
#[cfg(not(target_arch = "wasm32"))]
fn replace_lone_surrogates(body: &mut [u8]) -> bool {
    /// The UTF-16 unit of an escape `\uXXXX` at `at`.
    fn unit(body: &[u8], at: usize) -> Option<u16> {
        let hex = body.get(at..at + 6)?.strip_prefix(b"\\u")?;
        let hex = std::str::from_utf8(hex).ok()?;
        (hex.bytes().all(|b| b.is_ascii_hexdigit())).then(|| u16::from_str_radix(hex, 16).ok())?
    }
    let mut replaced = false;
    let mut i = 0;
    while i < body.len() {
        if body[i] != b'\\' {
            i += 1;
            continue;
        }
        i += match unit(body, i) {
            Some(0xD800..=0xDBFF) if matches!(unit(body, i + 6), Some(0xDC00..=0xDFFF)) => 12,
            Some(0xD800..=0xDFFF) => {
                body[i..i + 6].copy_from_slice(b"\\ufffd");
                replaced = true;
                6
            }
            Some(_) => 6,
            // Another escape (`\\`, `\"`): its second byte starts none.
            None => 2,
        };
    }
    replaced
}

#[cfg(not(target_arch = "wasm32"))]
const EXIT: &str = "exit";

/// The threads of the stdio transport.
#[cfg(not(target_arch = "wasm32"))]
pub(super) struct IoThreads {
    reader: std::thread::JoinHandle<io::Result<()>>,
    writer: std::thread::JoinHandle<io::Result<()>>,
}

#[cfg(not(target_arch = "wasm32"))]
impl IoThreads {
    /// Wait for the reader, then the writer: the first error either had.
    pub(super) fn join(self) -> io::Result<()> {
        match self.reader.join() {
            Ok(r) => r?,
            Err(panic) => std::panic::resume_unwind(panic),
        }
        match self.writer.join() {
            Ok(r) => r,
            Err(panic) => std::panic::resume_unwind(panic),
        }
    }
}

/// The connection over stdin and stdout: the sender of what the server
/// writes, the messages read (queued as they are read, so the server takes
/// them a batch at a time), and the two threads.
#[cfg(not(target_arch = "wasm32"))]
pub(super) fn stdio() -> io::Result<(Sender<Out>, Receiver<Message>, IoThreads)> {
    // A rendezvous channel, as lsp-server's: the server waits for the writer
    // to take each message, so a client that stops reading holds the server
    // back instead of filling its memory.
    let (out, outbox) = crossbeam_channel::bounded::<Out>(0);
    let writer = std::thread::Builder::new()
        .name("turtle-lsp-writer".into())
        .spawn(move || write_all(outbox, &mut io::stdout().lock()))?;
    let (inbox_tx, inbox) = unbounded();
    // The reader answers a frame it cannot decode, so the writer ends when
    // the server and the reader are both gone.
    let rejected = out.clone();
    let reader = std::thread::Builder::new()
        .name("turtle-lsp-reader".into())
        .spawn(move || read(&mut io::stdin().lock(), &inbox_tx, &rejected))?;
    Ok((out, inbox, IoThreads { reader, writer }))
}

/// What the server sent, for a host that reads it in the same thread.
pub(super) struct Outbox(Receiver<Out>);

impl Outbox {
    /// The messages sent since the last call.
    pub(super) fn try_iter(&self) -> impl Iterator<Item = Message> + '_ {
        self.0.try_iter().filter_map(Out::into_message)
    }
}

/// A sender for the server and the outbox it fills.
pub(super) fn memory() -> (Sender<Out>, Outbox) {
    let (tx, rx) = unbounded();
    (tx, Outbox(rx))
}

#[cfg(not(target_arch = "wasm32"))]
type Error = Box<dyn std::error::Error + Send + Sync>;

#[cfg(not(target_arch = "wasm32"))]
fn disconnected() -> Error {
    "disconnected channel".into()
}

/// Wait for the `initialize` request: its id and params. As lsp-server's
/// `Connection::initialize_start`: a request before it is answered
/// `ServerNotInitialized`, a notification before it is dropped, and `exit`
/// (or a response) ends the session with an error.
#[cfg(not(target_arch = "wasm32"))]
pub(super) fn initialize_start(
    out: &Sender<Out>,
    inbox: &Receiver<Message>,
) -> std::result::Result<(RequestId, Value), Error> {
    loop {
        match inbox.recv().map_err(|_| disconnected())? {
            Message::Request(req) if req.method == "initialize" => return Ok((req.id, req.params)),
            Message::Request(req) => not_initialized(out, &req, "initialize request")?,
            Message::Notification(n) if n.method != EXIT => {}
            msg => return Err(format!("expected initialize request, got {msg:?}").into()),
        }
    }
}

/// Answer `req`, which came before the handshake was over.
#[cfg(not(target_arch = "wasm32"))]
fn not_initialized(
    out: &Sender<Out>,
    req: &lsp_server::Request,
    expected: &str,
) -> std::result::Result<(), Error> {
    let resp = Response::new_err(
        req.id.clone(),
        ErrorCode::ServerNotInitialized as i32,
        format!("expected {expected}, got {req:?}"),
    );
    Ok(out.send(Out::Message(resp.into()))?)
}

/// Answer `initialize` (request `id`) with `result`, JSON text, and wait for
/// `initialized`, as [`initialize_start`] waits for `initialize`: a request
/// before it is answered `ServerNotInitialized`, a notification before it
/// (`$/setTrace`, a late `$/cancelRequest`) is dropped, and `exit` (or a
/// response) ends the session with an error.
#[cfg(not(target_arch = "wasm32"))]
pub(super) fn initialize_finish(
    out: &Sender<Out>,
    inbox: &Receiver<Message>,
    id: RequestId,
    result: String,
) -> std::result::Result<(), Error> {
    out.send(Out::Result { id, json: result })?;
    loop {
        match inbox.recv().map_err(|_| disconnected())? {
            Message::Notification(n) if n.method == "initialized" => return Ok(()),
            Message::Request(req) => not_initialized(out, &req, "initialized notification")?,
            Message::Notification(n) if n.method != EXIT => {}
            msg => return Err(format!("expected initialized notification, got: {msg:?}").into()),
        }
    }
}

/// `value` as JSON text: the text `serde_json::to_string` writes for
/// `serde_json::to_value(value)`, without building the `Value`. serde_json
/// is built without `preserve_order`, so a `Value` object is a `BTreeMap`:
/// its members come out sorted by key, and of a key given twice the last
/// value is kept. Here only an object's members wait, as text, to be
/// sorted; arrays are written as they come. Numbers whose `Value` writes
/// differently from the number itself (`f32`, `i128`, `u128`) go through
/// their `Value`.
pub(super) fn encode<T: ?Sized + Serialize>(value: &T) -> Result<String> {
    let mut out = Vec::new();
    value.serialize(Canonical(&mut out))?;
    // serde_json writes UTF-8 only.
    String::from_utf8(out).map_err(ser::Error::custom)
}

/// Writes one value as its `Value` would be written.
struct Canonical<'a>(&'a mut Vec<u8>);

impl<'a> Canonical<'a> {
    /// As serde_json writes `v`, which is how its `Value` writes too.
    fn plain<T: ?Sized + Serialize>(self, v: &T) -> Result<()> {
        serde_json::to_writer(&mut *self.0, v)
    }

    /// Through `v`'s `Value`.
    fn via_value<T: Serialize>(self, v: T) -> Result<()> {
        serde_json::to_writer(&mut *self.0, &serde_json::to_value(v)?)
    }

    /// `{"variant":`, the start of an externally tagged variant.
    fn variant(self, variant: &str) -> Result<&'a mut Vec<u8>> {
        self.0.push(b'{');
        serde_json::to_writer(&mut *self.0, variant)?;
        self.0.push(b':');
        Ok(self.0)
    }
}

impl<'a> Serializer for Canonical<'a> {
    type Ok = ();
    type Error = serde_json::Error;
    type SerializeSeq = Array<'a>;
    type SerializeTuple = Array<'a>;
    type SerializeTupleStruct = Array<'a>;
    type SerializeTupleVariant = Array<'a>;
    type SerializeMap = Object<'a>;
    type SerializeStruct = Object<'a>;
    type SerializeStructVariant = Object<'a>;

    fn serialize_bool(self, v: bool) -> Result<()> {
        self.plain(&v)
    }
    fn serialize_i8(self, v: i8) -> Result<()> {
        self.plain(&v)
    }
    fn serialize_i16(self, v: i16) -> Result<()> {
        self.plain(&v)
    }
    fn serialize_i32(self, v: i32) -> Result<()> {
        self.plain(&v)
    }
    fn serialize_i64(self, v: i64) -> Result<()> {
        self.plain(&v)
    }
    fn serialize_i128(self, v: i128) -> Result<()> {
        self.via_value(v)
    }
    fn serialize_u8(self, v: u8) -> Result<()> {
        self.plain(&v)
    }
    fn serialize_u16(self, v: u16) -> Result<()> {
        self.plain(&v)
    }
    fn serialize_u32(self, v: u32) -> Result<()> {
        self.plain(&v)
    }
    fn serialize_u64(self, v: u64) -> Result<()> {
        self.plain(&v)
    }
    fn serialize_u128(self, v: u128) -> Result<()> {
        self.via_value(v)
    }
    // Its `Value` holds it as an f64.
    fn serialize_f32(self, v: f32) -> Result<()> {
        self.via_value(v)
    }
    fn serialize_f64(self, v: f64) -> Result<()> {
        self.plain(&v)
    }
    fn serialize_char(self, v: char) -> Result<()> {
        self.plain(&v)
    }
    fn serialize_str(self, v: &str) -> Result<()> {
        self.plain(v)
    }
    fn serialize_bytes(self, v: &[u8]) -> Result<()> {
        self.plain(v)
    }
    fn serialize_none(self) -> Result<()> {
        self.serialize_unit()
    }
    fn serialize_some<T: ?Sized + Serialize>(self, value: &T) -> Result<()> {
        value.serialize(self)
    }
    fn serialize_unit(self) -> Result<()> {
        self.0.extend_from_slice(b"null");
        Ok(())
    }
    fn serialize_unit_struct(self, _name: &'static str) -> Result<()> {
        self.serialize_unit()
    }
    fn serialize_unit_variant(
        self,
        _name: &'static str,
        _index: u32,
        variant: &'static str,
    ) -> Result<()> {
        self.plain(variant)
    }
    fn serialize_newtype_struct<T: ?Sized + Serialize>(
        self,
        _name: &'static str,
        value: &T,
    ) -> Result<()> {
        value.serialize(self)
    }
    fn serialize_newtype_variant<T: ?Sized + Serialize>(
        self,
        _name: &'static str,
        _index: u32,
        variant: &'static str,
        value: &T,
    ) -> Result<()> {
        let out = self.variant(variant)?;
        value.serialize(Canonical(&mut *out))?;
        out.push(b'}');
        Ok(())
    }
    fn serialize_seq(self, _len: Option<usize>) -> Result<Array<'a>> {
        Ok(Array::new(self.0, "]"))
    }
    fn serialize_tuple(self, len: usize) -> Result<Array<'a>> {
        self.serialize_seq(Some(len))
    }
    fn serialize_tuple_struct(self, _name: &'static str, len: usize) -> Result<Array<'a>> {
        self.serialize_seq(Some(len))
    }
    fn serialize_tuple_variant(
        self,
        _name: &'static str,
        _index: u32,
        variant: &'static str,
        _len: usize,
    ) -> Result<Array<'a>> {
        Ok(Array::new(self.variant(variant)?, "]}"))
    }
    fn serialize_map(self, _len: Option<usize>) -> Result<Object<'a>> {
        Ok(Object::new(self.0, "}"))
    }
    fn serialize_struct(self, _name: &'static str, len: usize) -> Result<Object<'a>> {
        self.serialize_map(Some(len))
    }
    fn serialize_struct_variant(
        self,
        _name: &'static str,
        _index: u32,
        variant: &'static str,
        _len: usize,
    ) -> Result<Object<'a>> {
        Ok(Object::new(self.variant(variant)?, "}}"))
    }
}

/// An array, written element by element.
struct Array<'a> {
    out: &'a mut Vec<u8>,
    empty: bool,
    close: &'static str,
}

impl<'a> Array<'a> {
    fn new(out: &'a mut Vec<u8>, close: &'static str) -> Array<'a> {
        out.push(b'[');
        Array {
            out,
            empty: true,
            close,
        }
    }

    fn element<T: ?Sized + Serialize>(&mut self, value: &T) -> Result<()> {
        if !std::mem::take(&mut self.empty) {
            self.out.push(b',');
        }
        value.serialize(Canonical(&mut *self.out))
    }

    fn close(self) -> Result<()> {
        self.out.extend_from_slice(self.close.as_bytes());
        Ok(())
    }
}

impl ser::SerializeSeq for Array<'_> {
    type Ok = ();
    type Error = serde_json::Error;
    fn serialize_element<T: ?Sized + Serialize>(&mut self, value: &T) -> Result<()> {
        self.element(value)
    }
    fn end(self) -> Result<()> {
        self.close()
    }
}

impl ser::SerializeTuple for Array<'_> {
    type Ok = ();
    type Error = serde_json::Error;
    fn serialize_element<T: ?Sized + Serialize>(&mut self, value: &T) -> Result<()> {
        self.element(value)
    }
    fn end(self) -> Result<()> {
        self.close()
    }
}

impl ser::SerializeTupleStruct for Array<'_> {
    type Ok = ();
    type Error = serde_json::Error;
    fn serialize_field<T: ?Sized + Serialize>(&mut self, value: &T) -> Result<()> {
        self.element(value)
    }
    fn end(self) -> Result<()> {
        self.close()
    }
}

impl ser::SerializeTupleVariant for Array<'_> {
    type Ok = ();
    type Error = serde_json::Error;
    fn serialize_field<T: ?Sized + Serialize>(&mut self, value: &T) -> Result<()> {
        self.element(value)
    }
    fn end(self) -> Result<()> {
        self.close()
    }
}

/// An object: its members are kept as text until it ends, then written
/// sorted by key.
struct Object<'a> {
    out: &'a mut Vec<u8>,
    /// Each member's key, and where its value is in `values`.
    members: Vec<(Cow<'static, str>, std::ops::Range<usize>)>,
    values: Vec<u8>,
    /// The key given to `serialize_key`, for the next `serialize_value`.
    key: Option<String>,
    close: &'static str,
}

impl<'a> Object<'a> {
    fn new(out: &'a mut Vec<u8>, close: &'static str) -> Object<'a> {
        out.push(b'{');
        Object {
            out,
            members: Vec::new(),
            values: Vec::new(),
            key: None,
            close,
        }
    }

    fn member<T: ?Sized + Serialize>(&mut self, key: Cow<'static, str>, value: &T) -> Result<()> {
        let start = self.values.len();
        value.serialize(Canonical(&mut self.values))?;
        self.members.push((key, start..self.values.len()));
        Ok(())
    }

    fn close(mut self) -> Result<()> {
        // Stable: of a key given twice, the later value sorts after.
        self.members.sort_by(|a, b| a.0.cmp(&b.0));
        let mut empty = true;
        for (i, (key, value)) in self.members.iter().enumerate() {
            if self.members.get(i + 1).is_some_and(|next| next.0 == *key) {
                // A later value replaces it, as in a map.
                continue;
            }
            if !std::mem::take(&mut empty) {
                self.out.push(b',');
            }
            serde_json::to_writer(&mut *self.out, key.as_ref())?;
            self.out.push(b':');
            self.out.extend_from_slice(&self.values[value.clone()]);
        }
        self.out.extend_from_slice(self.close.as_bytes());
        Ok(())
    }
}

/// The text `key` takes as an object key: what serde_json's `Value` makes
/// of it (a string as itself, a number or a bool as its text, anything
/// else an error).
fn map_key<K: ?Sized + Serialize>(key: &K) -> Result<String> {
    struct OneKey<'k, K: ?Sized>(&'k K);
    impl<K: ?Sized + Serialize> Serialize for OneKey<'_, K> {
        fn serialize<S: Serializer>(&self, s: S) -> std::result::Result<S::Ok, S::Error> {
            use ser::SerializeMap as _;
            let mut map = s.serialize_map(Some(1))?;
            map.serialize_entry(self.0, &())?;
            map.end()
        }
    }
    match serde_json::to_value(OneKey(key))? {
        Value::Object(map) => map
            .into_iter()
            .next()
            .map(|(k, _)| k)
            .ok_or_else(|| ser::Error::custom("no key")),
        _ => Err(ser::Error::custom("no key")),
    }
}

impl ser::SerializeMap for Object<'_> {
    type Ok = ();
    type Error = serde_json::Error;
    fn serialize_key<T: ?Sized + Serialize>(&mut self, key: &T) -> Result<()> {
        self.key = Some(map_key(key)?);
        Ok(())
    }
    fn serialize_value<T: ?Sized + Serialize>(&mut self, value: &T) -> Result<()> {
        // A bug in the caller, as serde_json's own map says.
        let key = self
            .key
            .take()
            .expect("serialize_value called before serialize_key");
        self.member(Cow::Owned(key), value)
    }
    fn end(self) -> Result<()> {
        self.close()
    }
}

impl ser::SerializeStruct for Object<'_> {
    type Ok = ();
    type Error = serde_json::Error;
    fn serialize_field<T: ?Sized + Serialize>(
        &mut self,
        key: &'static str,
        value: &T,
    ) -> Result<()> {
        self.member(Cow::Borrowed(key), value)
    }
    fn end(self) -> Result<()> {
        self.close()
    }
}

impl ser::SerializeStructVariant for Object<'_> {
    type Ok = ();
    type Error = serde_json::Error;
    fn serialize_field<T: ?Sized + Serialize>(
        &mut self,
        key: &'static str,
        value: &T,
    ) -> Result<()> {
        self.member(Cow::Borrowed(key), value)
    }
    fn end(self) -> Result<()> {
        self.close()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lsp_server::{Notification, Request};
    use lsp_types::*;
    use serde_json::json;
    use std::collections::{BTreeMap, HashMap};

    /// The frame lsp-server writes for the response to `id` with `result`.
    fn lsp_server_frame(id: &RequestId, result: &impl Serialize) -> Vec<u8> {
        let mut w = Vec::new();
        Message::from(Response::new_ok(id.clone(), result))
            .write(&mut w)
            .unwrap();
        w
    }

    fn frame(id: &RequestId, result: &impl Serialize) -> Vec<u8> {
        let mut w = Vec::new();
        Out::Result {
            id: id.clone(),
            json: encode(result).unwrap(),
        }
        .write(&mut w)
        .unwrap();
        w
    }

    #[track_caller]
    fn same_frame(result: &impl Serialize) {
        for id in [
            RequestId::from(7),
            RequestId::from(-3),
            RequestId::from("turtle-\"1\"\u{e9}".to_string()),
        ] {
            let ours = String::from_utf8(frame(&id, result)).unwrap();
            let theirs = String::from_utf8(lsp_server_frame(&id, result)).unwrap();
            assert_eq!(ours, theirs);
        }
    }

    fn pos(line: u32, character: u32) -> Position {
        Position { line, character }
    }

    fn range(a: u32, b: u32) -> Range {
        Range {
            start: pos(a, 1),
            end: pos(b, 2),
        }
    }

    #[allow(deprecated)]
    fn symbol(name: &str, children: Option<Vec<DocumentSymbol>>) -> DocumentSymbol {
        DocumentSymbol {
            name: name.into(),
            detail: Some("ex:Thing \u{2014} \"quoted\"\n\ttab \\ \u{1}".into()),
            kind: SymbolKind::CLASS,
            tags: None,
            deprecated: None,
            range: range(1, 4),
            selection_range: range(1, 1),
            children,
        }
    }

    #[test]
    fn a_result_frame_is_the_bytes_lsp_server_writes() {
        same_frame(&Value::Null);
        same_frame(&());
        same_frame(&Option::<Hover>::None);
        same_frame(&"cancelled: a newer run replaced it");
        same_frame(&json!({"b": [1, -2, 2.5, 1e300, true, null], "a": {"z": "", "y": {}}, "": []}));
        let nested = vec![
            symbol(
                "ex:A",
                Some(vec![symbol("ex:p", None), symbol("ex:q", Some(vec![]))]),
            ),
            symbol("ex:B", None),
        ];
        same_frame(&Some(DocumentSymbolResponse::Nested(nested)));
        let edits = vec![TextEdit {
            range: range(0, 9),
            new_text: "@prefix ex: <http://e.org/> .\n".into(),
        }];
        let mut changes = HashMap::new();
        for u in ["file:///w/b.ttl", "file:///w/a.ttl", "file:///w/%C3%A9.ttl"] {
            changes.insert(u.parse::<Uri>().unwrap(), edits.clone());
        }
        same_frame(&WorkspaceEdit {
            changes: Some(changes),
            ..Default::default()
        });
        let report: DocumentDiagnosticReportResult =
            DocumentDiagnosticReport::Full(RelatedFullDocumentDiagnosticReport {
                related_documents: None,
                full_document_diagnostic_report: FullDocumentDiagnosticReport {
                    result_id: Some("3:1:0".into()),
                    items: vec![Diagnostic {
                        range: range(2, 2),
                        severity: Some(DiagnosticSeverity::WARNING),
                        code: Some(NumberOrString::String("undeclared-prefix".into())),
                        source: Some("turtle".into()),
                        message: "Prefix `ex:` is not declared".into(),
                        data: Some(json!({"prefix": "ex", "iri": "http://e.org/"})),
                        ..Default::default()
                    }],
                },
            })
            .into();
        same_frame(&report);
        same_frame(&CompletionResponse::List(CompletionList {
            is_incomplete: true,
            items: vec![CompletionItem {
                label: "ex:Thing".into(),
                kind: Some(CompletionItemKind::CLASS),
                sort_text: Some("0001".into()),
                data: Some(json!({"uri": "file:///w/a.ttl", "n": 3})),
                ..Default::default()
            }],
        }));
        same_frame(&SemanticTokensResult::Tokens(SemanticTokens {
            result_id: None,
            data: vec![SemanticToken {
                delta_line: 1,
                delta_start: 2,
                length: 3,
                token_type: 4,
                token_modifiers_bitset: 5,
            }],
        }));
        // Numbers a `Value` holds otherwise, keys that are not strings, and
        // the shapes of enum variants.
        #[derive(Serialize)]
        enum E {
            Unit,
            New(u8),
            Tuple(i8, f32),
            Struct { z: u8, a: u8 },
        }
        let mut keys = BTreeMap::new();
        keys.insert(10, "ten");
        keys.insert(9, "nine");
        same_frame(&(
            0.1f32,
            f32::NAN,
            f64::INFINITY,
            -0.0f64,
            u64::MAX,
            i64::MIN,
            7i128,
            'é',
            keys,
            [
                E::Unit,
                E::New(1),
                E::Tuple(-1, 0.5),
                E::Struct { z: 1, a: 2 },
            ],
        ));
        // A key given twice keeps its last value, as a `Value` map does.
        #[derive(Serialize)]
        struct Twice {
            b: u8,
            #[serde(flatten)]
            more: BTreeMap<&'static str, u8>,
        }
        same_frame(&Twice {
            b: 1,
            more: [("b", 2), ("a", 3)].into_iter().collect(),
        });
    }

    #[test]
    fn a_raw_result_reads_back_as_the_value() {
        let id = RequestId::from(4);
        let result = json!({"b": 1, "a": [1.5, "x"]});
        let back = Out::Result {
            id: id.clone(),
            json: encode(&result).unwrap(),
        }
        .into_message();
        match back {
            Some(Message::Response(r)) => {
                assert_eq!(r.id, id);
                assert_eq!(r.response_result.unwrap(), result);
            }
            other => panic!("{other:?}"),
        }
    }

    /// The frames in `bytes`, as their bodies.
    fn bodies(bytes: &[u8]) -> Vec<Value> {
        let mut r = bytes;
        let mut out = Vec::new();
        while let Some(m) = Message::read(&mut r).unwrap() {
            out.push(serde_json::to_value(m).unwrap());
        }
        out
    }

    #[test]
    fn a_message_sent_before_a_result_is_written_before_it() {
        let (tx, rx) = unbounded();
        let note = Notification::new("textDocument/publishDiagnostics".into(), json!({"n": 1}));
        tx.send(Out::Message(note.into())).unwrap();
        tx.send(Out::Result {
            id: RequestId::from(1),
            json: "[1]".into(),
        })
        .unwrap();
        tx.send(Out::Message(
            Response::new_ok(RequestId::from(2), ()).into(),
        ))
        .unwrap();
        drop(tx);
        let mut w = Vec::new();
        write_all(rx, &mut w).unwrap();
        assert_eq!(
            bodies(&w),
            [
                json!({"method": "textDocument/publishDiagnostics", "params": {"n": 1}}),
                json!({"id": 1, "result": [1]}),
                json!({"id": 2, "result": null}),
            ]
        );
    }

    fn request(id: i32, method: &str) -> Message {
        Request::new(id.into(), method.into(), json!({"capabilities": {}})).into()
    }

    fn notification(method: &str) -> Message {
        Notification::new(method.into(), Value::Null).into()
    }

    #[test]
    fn the_handshake_refuses_requests_before_initialize_and_waits_for_initialized() {
        let (out, outbox) = memory();
        let (tx, inbox) = unbounded();
        for m in [
            request(1, "textDocument/hover"),
            notification("textDocument/didOpen"),
            request(2, "initialize"),
            notification("initialized"),
        ] {
            tx.send(m).unwrap();
        }
        let (id, params) = initialize_start(&out, &inbox).unwrap();
        assert_eq!(
            (id.clone(), params),
            (2.into(), json!({"capabilities": {}}))
        );
        let refused: Vec<Message> = outbox.try_iter().collect();
        match refused.as_slice() {
            [Message::Response(r)] => {
                assert_eq!(r.id, 1.into());
                let e = r.response_result.as_ref().unwrap_err();
                assert_eq!(e.code, ErrorCode::ServerNotInitialized as i32);
                assert!(
                    e.message
                        .starts_with("expected initialize request, got Request")
                );
            }
            other => panic!("{other:?}"),
        }
        initialize_finish(&out, &inbox, id, "{\"capabilities\":{}}".into()).unwrap();
        match outbox.try_iter().collect::<Vec<_>>().as_slice() {
            [Message::Response(r)] => {
                assert_eq!(r.id, 2.into());
                assert_eq!(
                    r.response_result.as_ref().unwrap(),
                    &json!({"capabilities": {}})
                );
            }
            other => panic!("{other:?}"),
        }
        // Before `initialized`, a request is refused and a notification is
        // dropped (b2-T6-11); `exit` or a response ends the session.
        for m in [
            notification("$/setTrace"),
            request(5, "textDocument/hover"),
            notification("$/cancelRequest"),
            notification("initialized"),
        ] {
            tx.send(m).unwrap();
        }
        initialize_finish(&out, &inbox, 3.into(), "{}".into()).unwrap();
        match outbox.try_iter().collect::<Vec<_>>().as_slice() {
            [Message::Response(answer), Message::Response(refused)] => {
                assert_eq!((&answer.id, &refused.id), (&3.into(), &5.into()));
                let e = refused.response_result.as_ref().unwrap_err();
                assert_eq!(e.code, ErrorCode::ServerNotInitialized as i32);
                assert!(
                    e.message
                        .starts_with("expected initialized notification, got Request")
                );
            }
            other => panic!("{other:?}"),
        }
        for (end, got) in [
            (notification("exit"), "Notification"),
            (Response::new_ok(9.into(), ()).into(), "Response"),
        ] {
            tx.send(end).unwrap();
            let e = initialize_finish(&out, &inbox, 3.into(), "{}".into()).unwrap_err();
            let expected = format!("expected initialized notification, got: {got}");
            assert!(e.to_string().starts_with(&expected), "{e}");
        }
        drop(tx);
        let e = initialize_finish(&out, &inbox, 4.into(), "{}".into()).unwrap_err();
        assert_eq!(e.to_string(), "disconnected channel");
    }

    #[test]
    fn exit_before_initialize_ends_the_session_and_the_reader() {
        let (out, _outbox) = memory();
        let (tx, inbox) = unbounded();
        tx.send(notification("exit")).unwrap();
        let e = initialize_start(&out, &inbox).unwrap_err();
        assert!(
            e.to_string()
                .starts_with("expected initialize request, got Notification")
        );
        drop(tx);
        assert_eq!(
            initialize_start(&out, &inbox).unwrap_err().to_string(),
            "disconnected channel"
        );

        // The reader stops at `exit`: what follows is not read.
        let mut input = Vec::new();
        for m in [
            request(1, "initialize"),
            notification("exit"),
            request(2, "shutdown"),
        ] {
            m.write(&mut input).unwrap();
        }
        let (tx, read_back) = unbounded();
        read(&mut input.as_slice(), &tx, &memory().0).unwrap();
        let methods: Vec<String> = read_back
            .try_iter()
            .map(|m| match m {
                Message::Request(r) => r.method,
                Message::Notification(n) => n.method,
                other => panic!("{other:?}"),
            })
            .collect();
        assert_eq!(methods, ["initialize", "exit"]);
    }

    /// xorshift64: the same inputs on every run.
    struct Rng(u64);

    impl Rng {
        fn below(&mut self, n: usize) -> usize {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            (self.0 % n as u64) as usize
        }
    }

    /// `body` as one frame.
    fn framed(body: &[u8]) -> Vec<u8> {
        let mut frame = format!("Content-Length: {}\r\n\r\n", body.len()).into_bytes();
        frame.extend_from_slice(body);
        frame
    }

    /// What the reader makes of `input`: the messages, and what it answered.
    fn read_all(input: &[u8]) -> (Vec<Message>, Vec<Out>) {
        let (tx, inbox) = unbounded();
        let (out, answers) = unbounded();
        read(&mut &*input, &tx, &out).unwrap();
        (inbox.try_iter().collect(), answers.try_iter().collect())
    }

    /// Pieces of a JSON string, each as written and as the UTF-16 units it
    /// stands for. The last four are half a surrogate pair.
    const PIECES: [(&str, &[u16]); 14] = [
        ("a", &[0x61]),
        ("é", &[0xE9]),
        ("😀", &[0xD83D, 0xDE00]),
        (r"\n", &[0x0A]),
        (r#"\""#, &[0x22]),
        (r"\\", &[0x5C]),
        (r"\u00e9", &[0xE9]),
        (r"\ud83d\ude00", &[0xD83D, 0xDE00]),
        (r"\uD83D\uDE00", &[0xD83D, 0xDE00]),
        // A backslash and text, not an escape.
        (r"\\ud83d", &[0x5C, 0x75, 0x64, 0x38, 0x33, 0x64]),
        (r"\ud83d", &[0xD83D]),
        (r"\uDBFF", &[0xDBFF]),
        (r"\ude00", &[0xDE00]),
        (r"\uDC00", &[0xDC00]),
    ];
    const HALVES: usize = 4;

    #[test]
    fn a_lone_surrogate_is_read_as_one_replacement_character() {
        let mut rng = Rng(0x9E37_79B9_7F4A_7C15);
        let (mut repaired, mut plain) = (0, 0);
        for round in 0..2000 {
            // Three strings: a key, a value, and one that ends in a half.
            let mut halves = false;
            let mut strings = Vec::new();
            for last in [None, None, Some(PIECES.len() - 1 - rng.below(HALVES))] {
                let (mut written, mut units) = (String::new(), Vec::new());
                let pieces = (0..rng.below(6)).map(|_| rng.below(PIECES.len()));
                // Two rounds in three hold no half at all.
                let pieces = pieces
                    .chain(last)
                    .filter(|&p| round % 3 == 0 || p < PIECES.len() - HALVES);
                for p in pieces {
                    halves |= p >= PIECES.len() - HALVES;
                    written.push_str(PIECES[p].0);
                    units.extend_from_slice(PIECES[p].1);
                }
                strings.push((written, String::from_utf16_lossy(&units)));
            }
            let [(key, key_read), (value, value_read), (end, end_read)] = &strings[..] else {
                unreachable!()
            };
            let id = if round % 2 == 0 { "\"id\":7," } else { "" };
            let body = format!(
                "{{\"jsonrpc\":\"2.0\",{id}\"method\":\"m\",\"params\":{{\"k{key}\":[\"{value}\",\"{end}\"]}}}}"
            );
            let frame = framed(body.as_bytes());

            let (messages, answers) = read_all(&frame);
            assert!(answers.is_empty(), "{body}: {answers:?}");
            let [message] = &messages[..] else {
                panic!("{body}: {messages:?}")
            };
            // Each string is the one sent, with U+FFFD for each lone half:
            // as many UTF-16 units as the client counts.
            let params = match message {
                Message::Request(r) => &r.params,
                Message::Notification(n) => &n.params,
                Message::Response(_) => panic!("{body}"),
            };
            assert_eq!(
                params,
                &json!({ format!("k{key_read}"): [value_read, end_read] }),
                "{body}"
            );
            // A frame lsp-server can read is read as lsp-server reads it.
            match Message::read(&mut frame.as_slice()) {
                Ok(theirs) => {
                    plain += 1;
                    let theirs = serde_json::to_value(theirs.unwrap()).unwrap();
                    assert_eq!(serde_json::to_value(message).unwrap(), theirs, "{body}");
                }
                Err(_) => {
                    repaired += 1;
                    assert!(halves, "lsp-server refused a body with no half: {body}");
                }
            }
        }
        // Both kinds were generated.
        assert!(repaired > 300 && plain > 1300, "{repaired} {plain}");
    }

    #[test]
    fn a_body_that_is_no_message_is_answered_and_the_next_frame_is_read() {
        let bad: [(&[u8], ErrorCode); 7] = [
            (b"{not json", ErrorCode::ParseError),
            (b"", ErrorCode::ParseError),
            (b"{\x7f\xff\xfe}", ErrorCode::ParseError),
            (
                b"{\"jsonrpc\":\"2.0\",\"method\":\"\xff\"}",
                ErrorCode::ParseError,
            ),
            // A half as the last bytes of a body that ends early.
            (
                b"{\"jsonrpc\":\"2.0\",\"method\":\"\\ud83d",
                ErrorCode::ParseError,
            ),
            (b"[1,2]", ErrorCode::InvalidRequest),
            (
                b"{\"jsonrpc\":\"2.0\",\"params\":\"\\ud83d\"}",
                ErrorCode::InvalidRequest,
            ),
        ];
        let good = {
            let mut w = Vec::new();
            request(1, "textDocument/hover").write(&mut w).unwrap();
            w
        };
        for (body, code) in bad {
            let (messages, answers) = read_all(&[framed(body), good.clone()].concat());
            assert!(
                matches!(&messages[..], [Message::Request(r)] if r.id == 1.into()),
                "{messages:?}"
            );
            let mut written = Vec::new();
            for answer in answers {
                answer.write(&mut written).unwrap();
            }
            // One frame, an error response under a null id.
            let answer: Value = {
                let text = String::from_utf8(written).unwrap();
                let (head, body) = text.split_once("\r\n\r\n").unwrap();
                assert_eq!(head, format!("Content-Length: {}", body.len()));
                serde_json::from_str(body).unwrap()
            };
            assert_eq!(answer["jsonrpc"], "2.0");
            assert_eq!(answer["id"], Value::Null);
            assert_eq!(answer["error"]["code"], code as i32, "{answer}");
            assert!(answer["error"]["message"].is_string());
        }
    }

    #[test]
    fn a_frame_is_read_by_its_length_and_a_bad_header_ends_the_input() {
        // A body is read as its bytes come: one shorter than its length is
        // an error, and its length is not allocated first.
        let short = read_frame(&mut &b"Content-Length: 4000000000\r\n\r\n{}"[..]).unwrap_err();
        assert_eq!(short.kind(), io::ErrorKind::UnexpectedEof);
        // Other headers are skipped, and the name's case is ignored.
        let body = read_frame(&mut &b"Content-Type: x\r\ncontent-length: 2\r\n\r\n{}rest"[..]);
        assert_eq!(body.unwrap().unwrap(), b"{}");
        assert_eq!(read_frame(&mut &b""[..]).unwrap(), None);
        for header in [
            "Content-Length: abc\r\n\r\n{}",
            "Content-Length: -5\r\n\r\n{}",
            "X-Other: 1\r\n\r\n{}",
            "Content-Length: 2\n\n{}",
            "Content-Length:2\r\n\r\n{}",
        ] {
            let e = read_frame(&mut header.as_bytes()).unwrap_err();
            assert_eq!(e.kind(), io::ErrorKind::InvalidData, "{header:?}");
            // As lsp-server's reader.
            assert!(Message::read(&mut header.as_bytes()).is_err(), "{header:?}");
        }
    }
}
