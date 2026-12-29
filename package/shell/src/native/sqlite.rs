//! `RNGPUSQLite`: SQLite databases, for `expo-sqlite` (its native classes are
//! in `libraries/expo/sqlite.js`). SQLite itself is compiled in, so every
//! system has the same version of it, with full-text search and JSON.
//!
//! JavaScript names a database or a statement by a number and calls one
//! operation at a time: `call` answers at once, and `callLater` runs on a
//! thread of its own, so a slow query does not hold the window up. A blob
//! crosses as `{ "blob": <base64> }`.

use std::collections::HashMap;
use std::ffi::{c_char, c_int, c_void, CStr, CString};
use std::path::{Path, PathBuf};
use std::ptr::null_mut;
use std::sync::mpsc::channel;
use std::sync::{Arc, Mutex, PoisonError};

use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine;
use libsqlite3_sys as ffi;
use serde_json::{json, Map, Value};

use super::{string_arg, Host, Module, Promise};
use crate::file_url;

type Answer = Result<Value, String>;

/// `data_dir` is where the databases are without a folder of their own.
pub(super) fn module(data_dir: Option<PathBuf>, host: &Host) -> Module {
    let databases = Arc::new(Mutex::new(Databases::new(host.clone())));
    let (jobs, queue) = channel::<(Vec<Value>, Promise)>();
    let shared = databases.clone();
    std::thread::spawn(move || {
        for (args, promise) in queue {
            promise.settle(call(&shared, &args));
        }
    });
    let directory = data_dir.map(|dir| dir.join("Documents").join("SQLite"));
    Module::new()
        .constant("directory", json!(directory))
        .method("call", move |args| call(&databases, args))
        .promise("callLater", move |args, promise| {
            // The thread ends only with this module.
            let _ = jobs.send((args.to_vec(), promise));
        })
}

fn call(databases: &Mutex<Databases>, args: &[Value]) -> Answer {
    databases
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .call(string_arg(args, 0)?, &args[1..])
}

/// An open connection, closed with its statements when it is dropped.
struct Connection {
    raw: *mut ffi::sqlite3,
    /// What it was opened with, by which another open finds it.
    key: Option<(PathBuf, bool)>,
    /// How many times it was opened.
    users: u32,
    /// What the update hook emits through; SQLite holds its address.
    listener: Option<Box<Listener>>,
}

struct Listener {
    host: Host,
    connection: *mut ffi::sqlite3,
}

struct Statement {
    raw: *mut ffi::sqlite3_stmt,
    connection: u32,
}

// SAFETY: SQLite is compiled for use from several threads (its serialized
// mode, the default), and the mutex around `Databases` lets one in at a time.
unsafe impl Send for Connection {}
// SAFETY: as above.
unsafe impl Send for Statement {}

impl Drop for Connection {
    fn drop(&mut self) {
        // SAFETY: its statements are finalized before it, in `close` and by
        // the order of the fields of `Databases`.
        unsafe { ffi::sqlite3_close(self.raw) };
    }
}

impl Drop for Statement {
    fn drop(&mut self) {
        // SAFETY: a statement of an open connection, or null.
        unsafe { ffi::sqlite3_finalize(self.raw) };
    }
}

impl Connection {
    fn open(path: &CStr) -> Result<Self, String> {
        let mut raw = null_mut();
        // SAFETY: a NUL-terminated path and a place for the connection, which
        // must be closed even when opening fails.
        let code = unsafe { ffi::sqlite3_open(path.as_ptr(), &mut raw) };
        let connection = Self {
            raw,
            key: None,
            users: 1,
            listener: None,
        };
        connection.check(code)?;
        Ok(connection)
    }

    fn check(&self, code: c_int) -> Result<(), String> {
        match code {
            ffi::SQLITE_OK | ffi::SQLITE_ROW | ffi::SQLITE_DONE => Ok(()),
            _ => Err(self.error()),
        }
    }

    /// The last error, worded as expo-sqlite does on iOS.
    fn error(&self) -> String {
        // SAFETY: an open connection; the message is copied at once.
        unsafe {
            let message = CStr::from_ptr(ffi::sqlite3_errmsg(self.raw)).to_string_lossy();
            format!("Error code {}: {message}", ffi::sqlite3_errcode(self.raw))
        }
    }

    fn exec(&self, sql: &CStr) -> Result<(), String> {
        // SAFETY: an open connection and a NUL-terminated string; no callback.
        let code =
            unsafe { ffi::sqlite3_exec(self.raw, sql.as_ptr(), None, null_mut(), null_mut()) };
        self.check(code)
    }

    /// Emits an event for every row that changes.
    fn listen(&mut self, host: &Host) {
        let listener = Box::new(Listener {
            host: host.clone(),
            connection: self.raw,
        });
        let context: *const Listener = &*listener;
        // SAFETY: the context is boxed and lives in the connection, which
        // outlives its hook.
        unsafe {
            ffi::sqlite3_update_hook(self.raw, Some(row_changed), context as *mut c_void);
        }
        self.listener = Some(listener);
    }

    fn serialize(&self, name: &CStr) -> Answer {
        let mut size = 0;
        // SAFETY: SQLite allocates the copy and says its size, and this frees it.
        unsafe {
            let bytes = ffi::sqlite3_serialize(self.raw, name.as_ptr(), &mut size, 0);
            if bytes.is_null() {
                return Err(self.error());
            }
            let copy = blob(std::slice::from_raw_parts(bytes, size as usize));
            ffi::sqlite3_free(bytes.cast());
            Ok(copy)
        }
    }

    /// Makes `bytes`, a serialized database, the content of this one.
    fn deserialize(&self, bytes: &[u8]) -> Result<(), String> {
        let size = bytes.len() as i64;
        let flags = ffi::SQLITE_DESERIALIZE_FREEONCLOSE | ffi::SQLITE_DESERIALIZE_RESIZEABLE;
        // SAFETY: the copy is in memory SQLite allocated and, by the flags,
        // owns from here on, even when the call fails.
        let code = unsafe {
            let copy: *mut u8 = ffi::sqlite3_malloc64(bytes.len() as u64).cast();
            if copy.is_null() {
                return Err("no memory for the database".into());
            }
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), copy, bytes.len());
            // A database in memory cannot have a write-ahead log: these two say
            // that the file does without, as SQLite's documentation has it.
            if bytes.len() > 19 {
                copy.add(18).write_bytes(1, 2);
            }
            ffi::sqlite3_deserialize(self.raw, c"main".as_ptr(), copy, size, size, flags as _)
        };
        self.check(code)
    }
}

/// SQLite's update hook. It runs inside the call that changes the row.
unsafe extern "C" fn row_changed(
    listener: *mut c_void,
    action: c_int,
    database: *const c_char,
    table: *const c_char,
    row: ffi::sqlite3_int64,
) {
    // SAFETY: the context `listen` gave, whose connection is this one, and
    // strings valid for this call. A database in memory has no file name.
    let (host, file, database, table) = unsafe {
        let listener = &*listener.cast::<Listener>();
        let file = ffi::sqlite3_db_filename(listener.connection, database);
        (
            &listener.host,
            (!file.is_null()).then(|| CStr::from_ptr(file).to_string_lossy()),
            CStr::from_ptr(database).to_string_lossy(),
            CStr::from_ptr(table).to_string_lossy(),
        )
    };
    let kind = match action {
        ffi::SQLITE_INSERT => "insert",
        ffi::SQLITE_DELETE => "delete",
        ffi::SQLITE_UPDATE => "update",
        _ => "unknown",
    };
    host.emit(
        "RNGPUSQLiteChange",
        json!({
            "databaseName": database,
            "databaseFilePath": file.unwrap_or_default(),
            "tableName": table,
            "rowId": row,
            "typeId": kind,
        }),
    );
}

impl Statement {
    fn bind(&self, index: c_int, value: &Value) -> c_int {
        // SAFETY: a live statement; SQLite checks the index and copies the
        // text and the bytes (SQLITE_TRANSIENT) before it returns.
        unsafe {
            match value {
                Value::Null => ffi::sqlite3_bind_null(self.raw, index),
                Value::Bool(value) => ffi::sqlite3_bind_int(self.raw, index, (*value).into()),
                Value::Number(number) => match number.as_i64() {
                    Some(value) => ffi::sqlite3_bind_int64(self.raw, index, value),
                    None => {
                        let value = number.as_f64().unwrap_or(f64::NAN);
                        ffi::sqlite3_bind_double(self.raw, index, value)
                    }
                },
                Value::String(text) => ffi::sqlite3_bind_text64(
                    self.raw,
                    index,
                    text.as_ptr().cast(),
                    text.len() as u64,
                    ffi::SQLITE_TRANSIENT(),
                    ffi::SQLITE_UTF8 as u8,
                ),
                other => {
                    let bytes = bytes_of(other).unwrap_or_default();
                    ffi::sqlite3_bind_blob64(
                        self.raw,
                        index,
                        // A null pointer would bind NULL instead of no bytes.
                        bytes.as_ptr().cast(),
                        bytes.len() as u64,
                        ffi::SQLITE_TRANSIENT(),
                    )
                }
            }
        }
    }

    /// The place of a parameter: from 0 in an array, else its name.
    fn index_of(&self, key: &str, in_array: bool) -> Result<c_int, String> {
        if in_array {
            let place: c_int = key.parse().map_err(|_| "invalid bind parameter")?;
            return Ok(place.saturating_add(1));
        }
        let name = text(key)?;
        // SAFETY: a live statement and a NUL-terminated name.
        Ok(unsafe { ffi::sqlite3_bind_parameter_index(self.raw, name.as_ptr()) })
    }

    fn columns(&self) -> c_int {
        // SAFETY: a live statement, or null, which has no columns.
        unsafe { ffi::sqlite3_column_count(self.raw) }
    }

    fn names(&self) -> Value {
        (0..self.columns())
            .map(|i| {
                // SAFETY: the index is in range; the name is copied at once,
                // and null only without memory.
                unsafe {
                    let name = ffi::sqlite3_column_name(self.raw, i);
                    if name.is_null() {
                        return Value::Null;
                    }
                    CStr::from_ptr(name).to_string_lossy().into()
                }
            })
            .collect()
    }

    /// The values of the row the last step stopped at.
    fn row(&self) -> Value {
        (0..self.columns()).map(|i| self.value(i)).collect()
    }

    fn value(&self, i: c_int) -> Value {
        // SAFETY: called with a row at hand and an index in range. The bytes
        // stay valid until the next step, and are copied before it.
        unsafe {
            let bytes = |start: *const u8| match ffi::sqlite3_column_bytes(self.raw, i) {
                0 => &[][..],
                size => std::slice::from_raw_parts(start, size as usize),
            };
            match ffi::sqlite3_column_type(self.raw, i) {
                ffi::SQLITE_INTEGER => ffi::sqlite3_column_int64(self.raw, i).into(),
                ffi::SQLITE_FLOAT => ffi::sqlite3_column_double(self.raw, i).into(),
                ffi::SQLITE_TEXT => {
                    let text = bytes(ffi::sqlite3_column_text(self.raw, i));
                    String::from_utf8_lossy(text).into()
                }
                ffi::SQLITE_BLOB => blob(bytes(ffi::sqlite3_column_blob(self.raw, i).cast())),
                _ => Value::Null,
            }
        }
    }
}

struct Databases {
    // Statements are dropped before the connections they belong to.
    statements: HashMap<u32, Statement>,
    connections: HashMap<u32, Connection>,
    last_id: u32,
    host: Host,
}

impl Databases {
    fn new(host: Host) -> Self {
        Self {
            statements: HashMap::new(),
            connections: HashMap::new(),
            last_id: 0,
            host,
        }
    }

    fn next_id(&mut self) -> u32 {
        self.last_id += 1;
        self.last_id
    }

    fn call(&mut self, operation: &str, args: &[Value]) -> Answer {
        let done = |()| Value::Null;
        match operation {
            "open" => self.open(args),
            "deserialize" => {
                let connection = Connection::open(c":memory:")?;
                connection.deserialize(&bytes_of(args.first().unwrap_or(&Value::Null))?)?;
                Ok(self.keep(connection))
            }
            "listen" => {
                let id = id_arg(args, 0)?;
                let host = self.host.clone();
                self.connections.get_mut(&id).ok_or(CLOSED)?.listen(&host);
                Ok(Value::Null)
            }
            "close" => self.close(id_arg(args, 0)?).map(done),
            "exec" => self
                .connection(args, 0)?
                .exec(&text(string_arg(args, 1)?)?)
                .map(done),
            "inTransaction" => {
                // SAFETY: an open connection.
                let auto = unsafe { ffi::sqlite3_get_autocommit(self.connection(args, 0)?.raw) };
                Ok((auto == 0).into())
            }
            "serialize" => self
                .connection(args, 0)?
                .serialize(&text(string_arg(args, 1)?)?),
            "backup" => self.backup(args).map(done),
            "delete" => delete(&file_url::path(string_arg(args, 0)?)?).map(done),
            "import" => import(args).map(done),
            "prepare" => self.prepare(args),
            "run" => self.run(args),
            "step" => {
                let (statement, connection) = self.statement(args)?;
                Ok(step(statement, connection)?.unwrap_or(Value::Null))
            }
            "all" => {
                let (statement, connection) = self.statement(args)?;
                std::iter::from_fn(|| step(statement, connection).transpose()).collect()
            }
            "reset" => {
                let (statement, connection) = self.statement(args)?;
                // SAFETY: a live statement.
                connection
                    .check(unsafe { ffi::sqlite3_reset(statement.raw) })
                    .map(done)
            }
            "columnNames" => Ok(self.statement(args)?.0.names()),
            "finalize" => {
                self.statements.remove(&id_arg(args, 0)?).ok_or(CLOSED)?;
                Ok(Value::Null)
            }
            other => Err(format!("RNGPUSQLite has no operation {other:?}")),
        }
    }

    /// Opens a file, or finds the connection that has it open the same way,
    /// so that two parts of an app share one, as on a phone.
    fn open(&mut self, args: &[Value]) -> Answer {
        let name = string_arg(args, 0)?;
        let flag = |index| args.get(index).and_then(Value::as_bool).unwrap_or(false);
        let (own, listens) = (flag(1), flag(2));
        if name == ":memory:" {
            return Ok(self.keep(Connection::open(c":memory:")?));
        }
        let path = file_url::path(name)?;
        let key = (path.clone(), listens);
        if !own {
            let mut open = self.connections.iter_mut();
            if let Some((id, connection)) = open.find(|(_, c)| c.key.as_ref() == Some(&key)) {
                connection.users += 1;
                return Ok((*id).into());
            }
        }
        make_folder_of(&path)?;
        let mut connection = Connection::open(&text(&path.to_string_lossy())?)?;
        connection.key = (!own).then_some(key);
        Ok(self.keep(connection))
    }

    fn keep(&mut self, connection: Connection) -> Value {
        let id = self.next_id();
        self.connections.insert(id, connection);
        id.into()
    }

    fn close(&mut self, id: u32) -> Result<(), String> {
        let connection = self.connections.get_mut(&id).ok_or(CLOSED)?;
        connection.users -= 1;
        if connection.users == 0 {
            self.statements.retain(|_, s| s.connection != id);
            self.connections.remove(&id);
        }
        Ok(())
    }

    fn connection(&self, args: &[Value], index: usize) -> Result<&Connection, String> {
        let id = id_arg(args, index)?;
        self.connections.get(&id).ok_or_else(|| CLOSED.into())
    }

    fn statement(&self, args: &[Value]) -> Result<(&Statement, &Connection), String> {
        let statement = self.statements.get(&id_arg(args, 0)?).ok_or(CLOSED)?;
        let connection = self.connections.get(&statement.connection).ok_or(CLOSED)?;
        Ok((statement, connection))
    }

    fn prepare(&mut self, args: &[Value]) -> Answer {
        let sql = text(string_arg(args, 1)?)?;
        let connection = self.connection(args, 0)?;
        let mut raw = null_mut();
        // SAFETY: an open connection, a NUL-terminated string, and a place for
        // the statement, which stays null when the text is wrong or empty.
        let code = unsafe {
            ffi::sqlite3_prepare_v2(connection.raw, sql.as_ptr(), -1, &mut raw, null_mut())
        };
        connection.check(code)?;
        let connection = id_arg(args, 0)?;
        let id = self.next_id();
        self.statements.insert(id, Statement { raw, connection });
        Ok(id.into())
    }

    /// Runs a statement from its start with these parameters, to its first row.
    fn run(&self, args: &[Value]) -> Answer {
        let (statement, connection) = self.statement(args)?;
        let empty = Map::new();
        let params = args.get(1).and_then(Value::as_object).unwrap_or(&empty);
        let in_array = args.get(2).and_then(Value::as_bool).unwrap_or(false);
        // SAFETY: a live statement. A reset repeats the error of the last run,
        // which was already reported.
        unsafe {
            ffi::sqlite3_reset(statement.raw);
            ffi::sqlite3_clear_bindings(statement.raw);
        }
        for (key, value) in params {
            // A name the statement does not have is passed over.
            let index = statement.index_of(key, in_array)?;
            if index > 0 {
                connection.check(statement.bind(index, value))?;
            }
        }
        let first = step(statement, connection)?;
        // SAFETY: an open connection.
        let (row, changes) = unsafe {
            (
                ffi::sqlite3_last_insert_rowid(connection.raw),
                ffi::sqlite3_changes(connection.raw),
            )
        };
        Ok(json!({
            "lastInsertRowId": row,
            "changes": changes,
            "firstRowValues": first.unwrap_or_else(|| json!([])),
        }))
    }

    /// Copies one database over another: (to, its name, from, its name).
    fn backup(&self, args: &[Value]) -> Result<(), String> {
        let (to, from) = (self.connection(args, 0)?, self.connection(args, 2)?);
        let (to_name, from_name) = (text(string_arg(args, 1)?)?, text(string_arg(args, 3)?)?);
        // SAFETY: two open connections and NUL-terminated names; the backup is
        // finished before either can close.
        let code = unsafe {
            let backup =
                ffi::sqlite3_backup_init(to.raw, to_name.as_ptr(), from.raw, from_name.as_ptr());
            if backup.is_null() {
                return Err(to.error());
            }
            ffi::sqlite3_backup_step(backup, -1);
            ffi::sqlite3_backup_finish(backup)
        };
        to.check(code)
    }
}

const CLOSED: &str = "Access to closed resource";

/// The next row, or none after the last.
fn step(statement: &Statement, connection: &Connection) -> Result<Option<Value>, String> {
    // SAFETY: a live statement, or null, which is an error.
    match unsafe { ffi::sqlite3_step(statement.raw) } {
        ffi::SQLITE_ROW => Ok(Some(statement.row())),
        ffi::SQLITE_DONE => Ok(None),
        code => {
            let message = connection.error();
            // A statement left waiting for a lock would block every later commit.
            if code & 0xff == ffi::SQLITE_BUSY {
                // SAFETY: as above.
                unsafe { ffi::sqlite3_reset(statement.raw) };
            }
            Err(message)
        }
    }
}

fn make_folder_of(path: &Path) -> Result<(), String> {
    let Some(folder) = path.parent() else {
        return Ok(());
    };
    std::fs::create_dir_all(folder).map_err(|e| format!("cannot create {}: {e}", folder.display()))
}

fn delete(path: &Path) -> Result<(), String> {
    std::fs::remove_file(path).map_err(|e| format!("cannot delete {}: {e}", path.display()))?;
    // What a database that was not closed can leave behind.
    for suffix in ["-wal", "-shm", "-journal"] {
        let mut file = path.as_os_str().to_owned();
        file.push(suffix);
        let _ = std::fs::remove_file(file);
    }
    Ok(())
}

/// Copies a database that came with the app to where it is used:
/// (to, from, whether to replace one that is there).
fn import(args: &[Value]) -> Result<(), String> {
    let to = file_url::path(string_arg(args, 0)?)?;
    let from = file_url::path(string_arg(args, 1)?)?;
    if to.exists() && args.get(2) != Some(&Value::Bool(true)) {
        return Ok(());
    }
    make_folder_of(&to)?;
    std::fs::copy(&from, &to)
        .map(drop)
        .map_err(|e| format!("cannot copy {} to {}: {e}", from.display(), to.display()))
}

fn id_arg(args: &[Value], index: usize) -> Result<u32, String> {
    args.get(index)
        .and_then(Value::as_u64)
        .and_then(|id| id.try_into().ok())
        .ok_or_else(|| CLOSED.into())
}

fn text(text: &str) -> Result<CString, String> {
    CString::new(text).map_err(|_| "the text has a NUL character in it".into())
}

fn blob(bytes: &[u8]) -> Value {
    json!({ "blob": BASE64.encode(bytes) })
}

fn bytes_of(value: &Value) -> Result<Vec<u8>, String> {
    let base64 = value["blob"].as_str().ok_or("not a blob")?;
    BASE64.decode(base64).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::super::{Message, Modules};
    use super::*;

    fn ask(modules: &Modules, args: Value) -> Answer {
        let answer = modules.call("RNGPUSQLite", "call", &args.to_string(), 0)?;
        Ok(answer.map_or(Value::Null, |text| serde_json::from_str(&text).unwrap()))
    }

    #[test]
    fn values_come_back_as_they_were_bound() {
        let modules = Modules::new();
        let ok = |args| ask(&modules, args).unwrap();
        let db = ok(json!(["open", ":memory:"]));
        ok(json!(["exec", db, "CREATE TABLE t (a, b, c, d, e)"]));
        let insert = ok(json!([
            "prepare",
            db,
            "INSERT INTO t VALUES (?, ?, ?, $d, ?5)"
        ]));
        let blob = json!({ "blob": "AAH/" });
        let values = json!({ "0": 7, "1": 1.5, "2": "día\u{0}x", "3": null, "4": blob });
        let ran = ok(json!(["run", insert, values, true]));
        assert_eq!(
            ran,
            json!({ "lastInsertRowId": 1, "changes": 1, "firstRowValues": [] })
        );
        ok(json!(["run", insert, { "$d": "named", "$unknown": 1 }, false]));
        ok(json!(["finalize", insert]));
        let select = ok(json!(["prepare", db, "SELECT * FROM t"]));
        assert_eq!(
            ok(json!(["columnNames", select])),
            json!(["a", "b", "c", "d", "e"])
        );
        assert_eq!(
            ok(json!(["all", select])),
            json!([
                [7, 1.5, "día\u{0}x", null, blob],
                [null, null, null, "named", null]
            ])
        );
        ok(json!(["reset", select]));
        assert_eq!(ok(json!(["step", select]))[0], 7);

        // The same content in another database, by bytes and by a backup.
        let bytes = ok(json!(["serialize", db, "main"]));
        let copy = ok(json!(["deserialize", bytes]));
        let empty = ok(json!(["open", ":memory:"]));
        ok(json!(["backup", empty, "main", copy, "main"]));
        let count = ok(json!(["prepare", empty, "SELECT count(*) FROM t"]));
        assert_eq!(ok(json!(["step", count])), json!([2]));
    }

    #[test]
    fn errors_reach_javascript_and_closed_things_stay_closed() {
        let modules = Modules::new();
        let ok = |args| ask(&modules, args).unwrap();
        let error = |args| ask(&modules, args).unwrap_err();
        let db = ok(json!(["open", ":memory:"]));
        let message = error(json!(["prepare", db, "SELEC 1"]));
        assert!(message.contains("syntax error"), "{message}");
        ok(json!([
            "exec",
            db,
            "CREATE TABLE t (a UNIQUE); INSERT INTO t VALUES (1)"
        ]));
        let again = error(json!(["exec", db, "INSERT INTO t VALUES (1)"]));
        assert!(again.starts_with("Error code 19: UNIQUE"), "{again}");
        let empty = ok(json!(["prepare", db, ""]));
        assert!(ask(&modules, json!(["step", empty])).is_err());
        ok(json!(["exec", db, "BEGIN"]));
        assert_eq!(ok(json!(["inTransaction", db])), true);
        let statement = ok(json!(["prepare", db, "SELECT 1"]));
        ok(json!(["close", db]));
        assert_eq!(error(json!(["step", statement])), CLOSED);
        assert_eq!(error(json!(["exec", db, "SELECT 1"])), CLOSED);
    }

    #[test]
    fn a_file_is_shared_listened_to_and_deleted() {
        let folder = std::env::temp_dir().join(format!("rngpu-sqlite-{}", std::process::id()));
        let file = folder.join("deep").join("a b.db");
        let modules = Modules::new();
        let ok = |args| ask(&modules, args).unwrap();
        let first = ok(json!(["open", file, false, true]));
        assert_eq!(ok(json!(["open", file, false, true])), first);
        let own = ok(json!(["open", file_url::of(&file), true]));
        assert_ne!(own, first);
        ok(json!(["listen", first]));
        ok(json!([
            "exec",
            first,
            "CREATE TABLE t (a); INSERT INTO t VALUES (1)"
        ]));
        let Ok(Message::Emit { payload, .. }) = modules.messages.try_recv() else {
            panic!("no event for the row");
        };
        assert_eq!(payload["typeId"], "insert");
        assert!(payload["databaseFilePath"]
            .as_str()
            .unwrap()
            .ends_with("a b.db"));
        // The bytes of a database with a write-ahead log open in memory.
        ok(json!(["exec", first, "PRAGMA journal_mode = WAL"]));
        let bytes = ok(json!(["serialize", first, "main"]));
        let copy = ok(json!(["deserialize", bytes]));
        ok(json!(["exec", copy, "INSERT INTO t VALUES (2)"]));
        ok(json!(["close", first]));
        ok(json!(["exec", first, "SELECT 1"]));
        for id in [&first, &own] {
            ok(json!(["close", id]));
        }
        ok(json!(["delete", file]));
        assert!(!file.exists());
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_later_call_settles_its_promise() {
        let modules = Modules::new();
        let args = json!(["open", ":memory:"]).to_string();
        modules.call("RNGPUSQLite", "callLater", &args, 5).unwrap();
        let wait = std::time::Duration::from_secs(5);
        let Ok(Message::Settle { promise, result }) = modules.messages.recv_timeout(wait) else {
            panic!("no answer");
        };
        assert_eq!((promise, result), (5, Ok(json!(1))));
    }
}
