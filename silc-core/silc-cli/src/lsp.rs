//! Servidor LSP mínimo sobre stdio: JSON-RPC 2.0 + `Content-Length`.
//!
//! Soporta el ciclo de vida del protocolo, sincronización completa de
//! documentos y diagnósticos reales del frontend (reader S-exp + AST builder).
//! La finalización de código ofrece formas S-exp y tipos primitivos.
//!
//! El transporte usa stdin/stdout; los logs van a stderr (ver `main`).

use miette::{IntoDiagnostic, Result, WrapErr};
use serde_json::{json, Value};
use silc_frontend::error::ErrorFrontend;
use silc_frontend::reader::{self, Sexp};
use std::collections::HashMap;
use std::io::{self, BufRead, Write};

/// Palabras clave S-exp para completion (formas de cabeza + sub-formas).
const FORMA_CABEZA: &[&str] = &[
    "task",
    "struct",
    "model",
    "memory",
    "variant",
    "case",
    "service",
    "handler",
    "net",
    "protocol",
    "capability",
    "resource",
    "port",
    "bandwidth",
    "module",
    "export",
    "migration",
    "from",
    "to",
    "field",
    "record",
    "default",
    "restrictions",
    "params",
    "returns",
    "requires",
    "ensures",
    "body",
    "if",
    "else",
    "assert",
    "assume",
    "prove",
    "invariant",
    "while",
    "for",
    "let",
    "let-mut",
    "return",
    "request",
    "validate",
    "send",
    "recv",
    "spawn",
    "chan",
    "capacity",
    "io-read",
    "io-write",
    "io-send",
    "io-recv",
    "get",
    "ttl",
    "as",
];

const TIPOS: &[&str] = &[
    "i64",
    "f64",
    "booleano",
    "texto",
    "capacidad",
    "void",
    "USD",
    "EUR",
    "list",
    "map",
    "set",
    "tuple",
];

const PERMISOS: &[&str] = &["lectura_archivo", "escritura_archivo", "red", "ejecucion"];

const OPERADORES: &[&str] = &["+", "-", "*", "/", ">", "<", "==", "!=", ">=", "<="];

const LITERALES: &[&str] = &["verdadero", "falso"];

/// Estado de los documentos abiertos en el editor.
#[derive(Default)]
pub struct Servidor {
    documentos: HashMap<String, String>,
}

/// Resultado de procesar un mensaje: respuestas/notificaciones a enviar y si
/// el servidor debe terminar (mensaje `exit`).
pub struct Procesado {
    pub mensajes: Vec<Value>,
    pub terminar: bool,
}

impl Servidor {
    pub fn procesar(&mut self, msg: &Value) -> Procesado {
        let id = msg.get("id").cloned();
        let metodo = msg.get("method").and_then(Value::as_str).unwrap_or("");
        let params = msg.get("params").cloned().unwrap_or(Value::Null);
        let mut mensajes = Vec::new();
        let mut terminar = false;

        match metodo {
            "initialize" => mensajes.push(respuesta(
                id,
                json!({
                    "capabilities": {
                        "textDocumentSync": 1,
                        "completionProvider": { "resolveProvider": false },
                        "hoverProvider": true,
                        "definitionProvider": true,
                        "documentFormattingProvider": true
                    },
                    "serverInfo": { "name": "silc-lsp", "version": env!("CARGO_PKG_VERSION") }
                }),
            )),
            "initialized" => {}
            "shutdown" => mensajes.push(respuesta(id, Value::Null)),
            "exit" => terminar = true,
            "textDocument/didOpen" => {
                if let (Some(uri), Some(contenido)) = (
                    texto(&params, &["textDocument", "uri"]),
                    texto(&params, &["textDocument", "text"]),
                ) {
                    self.documentos.insert(uri.clone(), contenido.clone());
                    mensajes.push(self.publicar(&uri, &contenido));
                }
            }
            "textDocument/didChange" => {
                let uri = texto(&params, &["textDocument", "uri"]);
                let contenido = params
                    .get("contentChanges")
                    .and_then(Value::as_array)
                    .and_then(|cambios| cambios.last())
                    .and_then(|cambio| cambio.get("text"))
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
                if let Some(uri) = uri {
                    self.documentos.insert(uri.clone(), contenido.clone());
                    mensajes.push(self.publicar(&uri, &contenido));
                }
            }
            "textDocument/didClose" => {
                if let Some(uri) = texto(&params, &["textDocument", "uri"]) {
                    self.documentos.remove(&uri);
                    mensajes.push(self.publicar(&uri, ""));
                }
            }
            "textDocument/completion" => {
                let items: Vec<Value> = FORMA_CABEZA
                    .iter()
                    .map(|k| json!({ "label": k, "kind": 14 }))
                    .chain(TIPOS.iter().map(|t| json!({ "label": t, "kind": 25 })))
                    .chain(PERMISOS.iter().map(|p| json!({ "label": p, "kind": 25 })))
                    .chain(OPERADORES.iter().map(|o| json!({ "label": o, "kind": 25 })))
                    .chain(LITERALES.iter().map(|l| json!({ "label": l, "kind": 25 })))
                    .collect();
                mensajes.push(respuesta(
                    id,
                    json!({ "isIncomplete": false, "items": items }),
                ));
            }
            "textDocument/definition" => {
                let uri = texto(&params, &["textDocument", "uri"]);
                let pos = params.get("position");
                if let (Some(uri), Some(pos)) = (uri, pos) {
                    if let Some(def) = self.buscar_definicion(&uri, pos) {
                        mensajes.push(respuesta(id, def));
                    } else {
                        mensajes.push(respuesta(id, Value::Null));
                    }
                } else {
                    mensajes.push(respuesta(id, Value::Null));
                }
            }
            "textDocument/hover" => {
                let uri = texto(&params, &["textDocument", "uri"]);
                let pos = params.get("position");
                if let (Some(uri), Some(pos)) = (uri, pos) {
                    if let Some(hover) = self.informacion_hover(&uri, pos) {
                        mensajes.push(respuesta(id, hover));
                    } else {
                        mensajes.push(respuesta(id, Value::Null));
                    }
                } else {
                    mensajes.push(respuesta(id, Value::Null));
                }
            }
            "textDocument/formatting" => {
                let uri = texto(&params, &["textDocument", "uri"]);
                if let Some(uri) = uri {
                    if let Some(contenido) = self.documentos.get(&uri) {
                        let ediciones = self.formatear_documento(contenido);
                        mensajes.push(respuesta(id, json!(ediciones)));
                    } else {
                        mensajes.push(respuesta(id, Value::Null));
                    }
                } else {
                    mensajes.push(respuesta(id, Value::Null));
                }
            }
            _ => {
                if let Some(id) = id {
                    mensajes.push(json!({
                        "jsonrpc": "2.0",
                        "id": id,
                        "error": { "code": -32601, "message": format!("método no soportado: {metodo}") }
                    }));
                }
            }
        }

        Procesado { mensajes, terminar }
    }

    /// Busca la definición de un identificador en la posición dada.
    fn buscar_definicion(&self, uri: &str, pos_json: &Value) -> Option<Value> {
        let contenido = self.documentos.get(uri)?;
        let linea = pos_json.get("line")?.as_u64()? as usize;
        let columna = pos_json.get("character")?.as_u64()? as usize;
        let byte = offset_de_linea_columna(contenido, linea, columna)?;
        let (ident, _, _) = identificador_en_offset(contenido, byte)?;
        let formas = reader::leer(contenido).ok()?;
        let mut defs = Vec::new();
        for forma in &formas {
            recolectar_definiciones(forma, &mut defs);
        }
        let (_, _, inicio, fin) = defs.iter().find(|(n, _, _, _)| n == &ident)?;
        let (l, c) = posicion(contenido, *inicio);
        let (_, c_fin) = posicion(contenido, *fin);
        Some(json!({
            "uri": uri,
            "range": {
                "start": { "line": l, "character": c },
                "end": { "line": l, "character": c_fin }
            }
        }))
    }

    /// Devuelve información de hover para el identificador en la posición dada.
    fn informacion_hover(&self, uri: &str, pos_json: &Value) -> Option<Value> {
        let contenido = self.documentos.get(uri)?;
        let linea = pos_json.get("line")?.as_u64()? as usize;
        let columna = pos_json.get("character")?.as_u64()? as usize;
        let byte = offset_de_linea_columna(contenido, linea, columna)?;
        let (ident, _, _) = identificador_en_offset(contenido, byte)?;
        let formas = reader::leer(contenido).ok()?;
        let mut defs = Vec::new();
        for forma in &formas {
            recolectar_definiciones(forma, &mut defs);
        }
        let descripcion =
            if let Some((nombre, clase, _, _)) = defs.iter().find(|(n, _, _, _)| n == &ident) {
                format!("**{nombre}** — {clase} SIL")
            } else if FORMA_CABEZA.contains(&ident.as_str()) {
                format!("**{ident}** — forma SIL")
            } else if TIPOS.contains(&ident.as_str()) {
                format!("**{ident}** — tipo SIL")
            } else if PERMISOS.contains(&ident.as_str()) {
                format!("**{ident}** — permiso de capacidad SIL")
            } else if OPERADORES.contains(&ident.as_str()) {
                format!("**{ident}** — operador SIL")
            } else if LITERALES.contains(&ident.as_str()) {
                format!("**{ident}** — literal SIL")
            } else {
                return None;
            };
        let (l, c) = posicion(contenido, byte);
        Some(json!({
            "range": {
                "start": { "line": l, "character": c },
                "end": { "line": l, "character": c }
            },
            "contents": { "kind": "markdown", "value": descripcion }
        }))
    }

    /// Formatea el documento completo y devuelve una edición que lo reemplaza.
    fn formatear_documento(&self, contenido: &str) -> Vec<Value> {
        match reader::leer(contenido) {
            Ok(formas) if !formas.is_empty() => {
                let formateado = formatear_formas(&formas);
                let (linea, columna) = posicion(contenido, contenido.len());
                vec![json!({
                    "range": {
                        "start": { "line": 0, "character": 0 },
                        "end": { "line": linea, "character": columna }
                    },
                    "newText": formateado
                })]
            }
            _ => Vec::new(),
        }
    }

    fn publicar(&self, uri: &str, contenido: &str) -> Value {
        json!({
            "jsonrpc": "2.0",
            "method": "textDocument/publishDiagnostics",
            "params": { "uri": uri, "diagnostics": diagnosticos(contenido) }
        })
    }
}

fn respuesta(id: Option<Value>, resultado: Value) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": id.unwrap_or(Value::Null),
        "result": resultado
    })
}

fn texto(params: &Value, ruta: &[&str]) -> Option<String> {
    let mut actual = params;
    for clave in ruta {
        actual = actual.get(clave)?;
    }
    actual.as_str().map(str::to_string)
}

/// Diagnósticos del documento: primer error del AST builder.
fn diagnosticos(fuente: &str) -> Vec<Value> {
    match silc_frontend::a_ast::parsear(fuente) {
        Ok(_) => Vec::new(),
        Err(error) => {
            let (inicio, longitud) = span_de_error(&error, fuente);
            vec![diagnostico(fuente, inicio, longitud, error.to_string())]
        }
    }
}

fn span_de_error(error: &ErrorFrontend, _fuente: &str) -> (usize, usize) {
    match error {
        ErrorFrontend::CaracterDesconocido { span, .. }
        | ErrorFrontend::TokenInesperado { span, .. }
        | ErrorFrontend::ExpresionDemasiadoProfunda { span, .. }
        | ErrorFrontend::FormaDesconocida { span, .. }
        | ErrorFrontend::AridadIncorrecta { span, .. }
        | ErrorFrontend::IdentificadorInvalido { span, .. } => (span.offset(), span.len()),
        ErrorFrontend::FinInesperado => (usize::MAX, 0),
    }
}

fn diagnostico(fuente: &str, inicio: usize, longitud: usize, mensaje: String) -> Value {
    let inicio = inicio.min(fuente.len());
    let fin = (inicio + longitud).min(fuente.len());
    let (linea_ini, col_ini) = posicion(fuente, inicio);
    let (linea_fin, col_fin) = posicion(fuente, fin);
    json!({
        "range": {
            "start": { "line": linea_ini, "character": col_ini },
            "end": { "line": linea_fin, "character": col_fin }
        },
        "severity": 1,
        "source": "silc",
        "message": mensaje
    })
}

/// Convierte un desplazamiento en bytes a (línea, columna UTF-16).
fn posicion(fuente: &str, byte: usize) -> (u32, u32) {
    let mut linea = 0u32;
    let mut columna = 0u32;
    for (indice, caracter) in fuente.char_indices() {
        if indice >= byte {
            break;
        }
        if caracter == '\n' {
            linea += 1;
            columna = 0;
        } else {
            columna += caracter.len_utf16() as u32;
        }
    }
    (linea, columna)
}

/// Convierte (línea, columna UTF-16) a byte offset. `None` si queda fuera.
fn offset_de_linea_columna(fuente: &str, linea: usize, columna: usize) -> Option<usize> {
    let mut l = 0usize;
    let mut col = 0usize;
    for (offset, ch) in fuente.char_indices() {
        if l == linea && col == columna {
            return Some(offset);
        }
        if ch == '\n' {
            if l == linea {
                return Some(offset);
            }
            l += 1;
            col = 0;
        } else {
            col += ch.len_utf16();
        }
    }
    if l == linea && col == columna {
        Some(fuente.len())
    } else {
        None
    }
}

/// Devuelve (texto, inicio_byte, fin_byte) del identificador en ese offset.
fn identificador_en_offset(fuente: &str, offset: usize) -> Option<(String, usize, usize)> {
    let bytes = fuente.as_bytes();
    if offset > bytes.len() {
        return None;
    }
    let mut i = offset.min(bytes.len());
    if i < bytes.len() && !es_char_ident(bytes[i]) {
        return None;
    }
    while i > 0 && es_char_ident(bytes[i - 1]) {
        i -= 1;
    }
    let mut fin = i;
    while fin < bytes.len() && es_char_ident(bytes[fin]) {
        fin += 1;
    }
    if i == fin {
        return None;
    }
    Some((fuente[i..fin].to_string(), i, fin))
}

/// True si el byte es válido dentro de un identificador ASCII.
fn es_char_ident(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'-' || b == b'_'
}

/// Clase de definición para hover según la forma de cabeza.
fn clase_definicion(cabeza: &str) -> Option<&'static str> {
    match cabeza {
        "task" => Some("tarea"),
        "struct" | "model" | "record" => Some("estructura"),
        "memory" => Some("memoria persistente"),
        "variant" => Some("variante"),
        "case" => Some("caso"),
        "service" => Some("servicio"),
        "handler" => Some("manejador"),
        "capability" => Some("capacidad"),
        "resource" => Some("recurso"),
        "port" => Some("puerto"),
        "net" => Some("red"),
        "protocol" => Some("protocolo"),
        "module" => Some("módulo"),
        "migration" => Some("migración"),
        _ => None,
    }
}

/// Recolecta definiciones (nombre, clase, inicio, fin) en una S-exp.
fn recolectar_definiciones(sexp: &Sexp, defs: &mut Vec<(String, &'static str, usize, usize)>) {
    if let Sexp::Lista { items, .. } = sexp {
        if let Some(cabeza) = items.first().and_then(|s| match s {
            Sexp::Atomo { texto, .. } => Some(texto.as_str()),
            _ => None,
        }) {
            if let Some(clase) = clase_definicion(cabeza) {
                if let Some(Sexp::Atomo {
                    texto: nombre,
                    span,
                }) = items.get(1)
                {
                    defs.push((nombre.clone(), clase, span.start, span.end));
                }
            }
        }
        for item in items {
            recolectar_definiciones(item, defs);
        }
    }
}

/// Formatea las formas de nivel superior con indentación de 2 espacios.
fn formatear_formas(formas: &[Sexp]) -> String {
    const ANCHO_MAX: usize = 100;
    let mut salida = String::new();
    for (i, forma) in formas.iter().enumerate() {
        if i > 0 {
            salida.push('\n');
        }
        formatear_sexp(&mut salida, forma, 0, ANCHO_MAX);
    }
    salida
}

/// Formatea una S-exp: líneas cortas quedan en una línea; las largas se abren.
fn formatear_sexp(salida: &mut String, sexp: &Sexp, nivel: usize, ancho_max: usize) {
    match sexp {
        Sexp::Atomo { texto, .. } => salida.push_str(texto),
        Sexp::Texto { valor, .. } => {
            salida.push('"');
            salida.push_str(&escapar_texto(valor));
            salida.push('"');
        }
        Sexp::Lista { items, .. } => {
            if items.is_empty() {
                salida.push_str("()");
                return;
            }
            let mut una_linea = String::new();
            escribir_en_linea(&mut una_linea, items);
            if una_linea.len() + nivel * 2 <= ancho_max {
                salida.push('(');
                for (i, item) in items.iter().enumerate() {
                    if i > 0 {
                        salida.push(' ');
                    }
                    formatear_sexp(salida, item, nivel, ancho_max);
                }
                salida.push(')');
            } else {
                let indent = "  ".repeat(nivel + 1);
                salida.push('(');
                for (i, item) in items.iter().enumerate() {
                    if i > 0 {
                        salida.push('\n');
                        salida.push_str(&indent);
                    }
                    formatear_sexp(salida, item, nivel + 1, ancho_max);
                }
                salida.push('\n');
                salida.push_str(&"  ".repeat(nivel));
                salida.push(')');
            }
        }
    }
}

/// Escribe S-exps en una sola línea (para medir el ancho).
fn escribir_en_linea(salida: &mut String, items: &[Sexp]) {
    for (i, item) in items.iter().enumerate() {
        if i > 0 {
            salida.push(' ');
        }
        match item {
            Sexp::Atomo { texto, .. } => salida.push_str(texto),
            Sexp::Texto { valor, .. } => {
                salida.push('"');
                salida.push_str(&escapar_texto(valor));
                salida.push('"');
            }
            Sexp::Lista { items: sub, .. } => {
                salida.push('(');
                escribir_en_linea(salida, sub);
                salida.push(')');
            }
        }
    }
}

/// Escapa caracteres especiales en strings SIL.
fn escapar_texto(valor: &str) -> String {
    let mut s = String::with_capacity(valor.len());
    for c in valor.chars() {
        match c {
            '\\' => s.push_str("\\\\"),
            '"' => s.push_str("\\\""),
            '\n' => s.push_str("\\n"),
            '\r' => s.push_str("\\r"),
            '\t' => s.push_str("\\t"),
            _ => s.push(c),
        }
    }
    s
}

/// Sirve LSP por stdio hasta recibir `exit` o cerrarse la entrada.
pub fn servir() -> Result<()> {
    let entrada = io::stdin();
    let mut lector = io::BufReader::new(entrada.lock());
    let mut salida = io::stdout();
    let mut servidor = Servidor::default();

    while let Some(cuerpo) = leer_mensaje(&mut lector).into_diagnostic()? {
        let mensaje: Value = match serde_json::from_str(&cuerpo) {
            Ok(m) => m,
            Err(error) => {
                eprintln!("silc lsp: JSON inválido: {error}");
                continue;
            }
        };
        let procesado = servidor.procesar(&mensaje);
        for respuesta in procesado.mensajes {
            escribir_mensaje(&mut salida, &respuesta)?;
        }
        if procesado.terminar {
            break;
        }
    }
    Ok(())
}

fn leer_mensaje<R: BufRead>(lector: &mut R) -> io::Result<Option<String>> {
    let mut longitud: Option<usize> = None;
    loop {
        let mut linea = String::new();
        if lector.read_line(&mut linea)? == 0 {
            return Ok(None);
        }
        let linea = linea.trim_end_matches(['\r', '\n']);
        if linea.is_empty() {
            break;
        }
        if let Some(valor) = linea.strip_prefix("Content-Length:") {
            longitud = valor.trim().parse::<usize>().ok();
        }
    }
    let Some(longitud) = longitud else {
        return Ok(None);
    };
    let mut cuerpo = vec![0u8; longitud];
    lector.read_exact(&mut cuerpo)?;
    Ok(Some(String::from_utf8_lossy(&cuerpo).into_owned()))
}

fn escribir_mensaje<W: Write>(salida: &mut W, mensaje: &Value) -> Result<()> {
    let cuerpo = serde_json::to_string(mensaje).into_diagnostic()?;
    write!(salida, "Content-Length: {}\r\n\r\n{}", cuerpo.len(), cuerpo)
        .into_diagnostic()
        .wrap_err("no se pudo escribir la respuesta LSP")?;
    salida.flush().into_diagnostic()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn initialize_declara_sincronizacion_y_completion() {
        let mut s = Servidor::default();
        let r = s.procesar(&json!({
            "id": 1,
            "method": "initialize",
            "params": { "capabilities": {} }
        }));
        let capacidades = &r.mensajes[0]["result"]["capabilities"];
        assert_eq!(capacidades["textDocumentSync"], 1);
        assert!(capacidades["completionProvider"].is_object());
    }

    #[test]
    fn exit_termina_el_servidor() {
        let mut s = Servidor::default();
        let r = s.procesar(&json!({ "id": 1, "method": "exit" }));
        assert!(r.terminar);
    }

    #[test]
    fn codigo_valido_no_publica_diagnosticos() {
        let mut s = Servidor::default();
        let src = "(task f (params) (returns i64) (body (return 42)))";
        let r = s.procesar(&json!({
            "method": "textDocument/didOpen",
            "params": { "textDocument": { "uri": "file:///test.sil", "text": src } }
        }));
        let diag = r.mensajes[0]
            .get("params")
            .unwrap()
            .get("diagnostics")
            .unwrap()
            .as_array()
            .unwrap();
        assert!(diag.is_empty(), "diagnósticos inesperados: {diag:?}");
    }

    #[test]
    fn did_open_publica_diagnosticos_de_sintaxis() {
        let mut s = Servidor::default();
        // Un error real: paréntesis sin cerrar
        let src = "(task f (params";
        let r = s.procesar(&json!({
            "method": "textDocument/didOpen",
            "params": { "textDocument": { "uri": "file:///test.sil", "text": src } }
        }));
        let diag = r.mensajes[0]
            .get("params")
            .unwrap()
            .get("diagnostics")
            .unwrap()
            .as_array()
            .unwrap();
        assert!(!diag.is_empty());
    }

    #[test]
    fn did_close_limpia_diagnosticos() {
        let mut s = Servidor::default();
        let src = "(task f (params) (returns i64) (body (return 42)))";
        s.procesar(&json!({
            "method": "textDocument/didOpen",
            "params": { "textDocument": { "uri": "file:///test.sil", "text": src } }
        }));
        let r = s.procesar(&json!({
            "method": "textDocument/didClose",
            "params": { "textDocument": { "uri": "file:///test.sil" } }
        }));
        let diag = r.mensajes[0]
            .get("params")
            .unwrap()
            .get("diagnostics")
            .unwrap()
            .as_array()
            .unwrap();
        assert!(diag.is_empty());
    }

    #[test]
    fn caracter_invalido_genera_diagnostico_lexico() {
        let mut s = Servidor::default();
        let src = "(task f (params) (body (return @)))"; // @ no es válido
        let r = s.procesar(&json!({
            "method": "textDocument/didOpen",
            "params": { "textDocument": { "uri": "file:///test.sil", "text": src } }
        }));
        let diag = r.mensajes[0]
            .get("params")
            .unwrap()
            .get("diagnostics")
            .unwrap()
            .as_array()
            .unwrap();
        assert!(!diag.is_empty());
    }

    #[test]
    fn posicion_cuenta_utf16() {
        assert_eq!(posicion("a", 0), (0, 0));
        assert_eq!(posicion("a\nb", 2), (1, 0));
        assert_eq!(posicion("a\nb", 1), (0, 1));
    }

    #[test]
    fn metodo_desconocido_devuelve_error_solo_si_es_request() {
        let mut s = Servidor::default();
        // Notificación (sin id) no debe responder
        let r = s.procesar(&json!({ "method": "inexistente" }));
        assert!(r.mensajes.is_empty());
        // Request (con id) debe responder con error
        let r = s.procesar(&json!({ "id": 1, "method": "inexistente" }));
        assert_eq!(
            r.mensajes[0].get("error").unwrap().get("code").unwrap(),
            -32601
        );
    }

    #[test]
    fn completion_devuelve_palabras_clave_y_tipos() {
        let mut s = Servidor::default();
        let r = s.procesar(&json!({
            "id": 1,
            "method": "textDocument/completion",
            "params": {}
        }));
        let items = r.mensajes[0]
            .get("result")
            .unwrap()
            .get("items")
            .unwrap()
            .as_array()
            .unwrap();
        let labels: Vec<&str> = items
            .iter()
            .filter_map(|i| i.get("label").and_then(Value::as_str))
            .collect();
        assert!(labels.contains(&"task"));
        assert!(labels.contains(&"if"));
        assert!(labels.contains(&"i64"));
        assert!(labels.contains(&"list"));
    }

    #[test]
    fn did_change_reemplaza_el_contenido() {
        let mut s = Servidor::default();
        let src1 = "(task f (params) (returns i64) (body (return 1)))";
        s.procesar(&json!({
            "method": "textDocument/didOpen",
            "params": { "textDocument": { "uri": "file:///test.sil", "text": src1 } }
        }));
        let src2 = "(task f (params) (returns i64) (body (return 2)))";
        let r = s.procesar(&json!({
            "method": "textDocument/didChange",
            "params": {
                "textDocument": { "uri": "file:///test.sil" },
                "contentChanges": [{ "text": src2 }]
            }
        }));
        let diag = r.mensajes[0]
            .get("params")
            .unwrap()
            .get("diagnostics")
            .unwrap()
            .as_array()
            .unwrap();
        assert!(diag.is_empty());
    }

    #[test]
    fn hover_muestra_informacion_de_tipos() {
        let mut s = Servidor::default();
        let src = "(task sumar (params (a i64) (b i64)) (returns i64) (body))";
        s.procesar(&json!({
            "method": "textDocument/didOpen",
            "params": { "textDocument": { "uri": "file:///test.sil", "text": src } }
        }));
        // Hover sobre "sumar" (posición 7, columna 8 en 0-index)
        let r = s.procesar(&json!({
            "id": 2,
            "method": "textDocument/hover",
            "params": {
                "textDocument": { "uri": "file:///test.sil" },
                "position": { "line": 0, "character": 8 }
            }
        }));
        let hover = &r.mensajes[0].get("result").unwrap();
        let value = hover
            .get("contents")
            .unwrap()
            .get("value")
            .unwrap()
            .as_str()
            .unwrap();
        assert!(value.contains("sumar"));
        assert!(value.contains("tarea"));
    }

    #[test]
    fn hover_tipos_no_es_definicion_explorada() {
        let mut s = Servidor::default();
        let src = "(task f (params) (returns i64) (body))";
        s.procesar(&json!({
            "method": "textDocument/didOpen",
            "params": { "textDocument": { "uri": "file:///test.sil", "text": src } }
        }));
        // Hover sobre un espacio - no debería haber hover
        let r = s.procesar(&json!({
            "id": 3,
            "method": "textDocument/hover",
            "params": {
                "textDocument": { "uri": "file:///test.sil" },
                "position": { "line": 0, "character": 5 }
            }
        }));
        let hover = &r.mensajes[0].get("result").unwrap();
        assert!(hover.is_null() || hover.get("contents").is_none());
    }

    #[test]
    fn hover_posicion_en_paren_no_es_identificador() {
        let mut s = Servidor::default();
        let src = "(task f (params) (body))";
        s.procesar(&json!({
            "method": "textDocument/didOpen",
            "params": { "textDocument": { "uri": "file:///test.sil", "text": src } }
        }));
        // Hover sobre posición (0, 0) - el '(' no es un identificador
        let r = s.procesar(&json!({
            "id": 4,
            "method": "textDocument/hover",
            "params": {
                "textDocument": { "uri": "file:///test.sil" },
                "position": { "line": 0, "character": 0 }
            }
        }));
        let result = &r.mensajes[0].get("result").unwrap();
        // No debería haber contenido porque no es un identificador válido
        assert!(result.is_null() || result.get("contents").is_none());
    }

    #[test]
    fn definicion_devuelve_rango_de_la_definicion() {
        let mut s = Servidor::default();
        let src = "(task sumar (params (a i64) (b i64)) (returns i64) (body (return 0)))";
        s.procesar(&json!({
            "method": "textDocument/didOpen",
            "params": { "textDocument": { "uri": "file:///test.sil", "text": src } }
        }));
        // Ir a la definición de "sumar"
        let r = s.procesar(&json!({
            "id": 5,
            "method": "textDocument/definition",
            "params": {
                "textDocument": { "uri": "file:///test.sil" },
                "position": { "line": 0, "character": 8 }
            }
        }));
        let def = &r.mensajes[0].get("result").unwrap();
        let uri = def.get("uri").unwrap().as_str().unwrap();
        assert_eq!(uri, "file:///test.sil");
    }

    #[test]
    fn definicion_simbolo_inexistente_devuelve_null() {
        let mut s = Servidor::default();
        let src = "(task f (params) (body))";
        s.procesar(&json!({
            "method": "textDocument/didOpen",
            "params": { "textDocument": { "uri": "file:///test.sil", "text": src } }
        }));
        let r = s.procesar(&json!({
            "id": 6,
            "method": "textDocument/definition",
            "params": {
                "textDocument": { "uri": "file:///test.sil" },
                "position": { "line": 0, "character": 8 }
            }
        }));
        let result = &r.mensajes[0].get("result").unwrap();
        assert!(result.is_null());
    }

    #[test]
    fn formatear_documento_devuelve_edicion() {
        let mut s = Servidor::default();
        let src = "(task f(params)(returns i64)(body (return 42)))";
        s.procesar(&json!({
            "method": "textDocument/didOpen",
            "params": { "textDocument": { "uri": "file:///test.sil", "text": src } }
        }));
        let r = s.procesar(&json!({
            "id": 7,
            "method": "textDocument/formatting",
            "params": {
                "textDocument": { "uri": "file:///test.sil" }
            }
        }));
        let ediciones = r.mensajes[0]
            .get("result")
            .unwrap()
            .as_array()
            .expect("expected array of edits");
        assert!(!ediciones.is_empty());
    }

    #[test]
    fn formatear_documento_sin_s_exp_devuelve_lista_vacia() {
        let mut s = Servidor::default();
        // Texto sin ninguna S-exp válida - parentesis desbalanceados
        let src = "(task sin paréntesis cerrado";
        s.procesar(&json!({
            "method": "textDocument/didOpen",
            "params": { "textDocument": { "uri": "file:///test.sil", "text": src } }
        }));
        let r = s.procesar(&json!({
            "id": 8,
            "method": "textDocument/formatting",
            "params": {
                "textDocument": { "uri": "file:///test.sil" }
            }
        }));
        let ediciones = r.mensajes[0].get("result").unwrap();
        let arr = ediciones.as_array().expect("expected array");
        assert!(arr.is_empty());
    }
}
