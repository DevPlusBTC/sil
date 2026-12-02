//! Property-based tests para silc-frontend S-exp
//! Valida invariantes estructurales: reader/AST round-trip, AST well-formedness.

use proptest::prelude::*;
use silc_frontend::{a_ast::parsear, ast::*};
use std::fmt::Write as FmtWrite;

/// Símbolos reservados en S-exp (no identificadores válidos)
const RESERVADOS: &[&str] = &[
    "verdadero",
    "falso", // literales booleanos
    "+",
    "-",
    "*",
    "/", // operadores aritméticos
    ">",
    "<",
    "==",
    "!=",
    ">=",
    "<=", // operadores relacionales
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
    "get",
    "ttl",
    "as",
];

fn ident_strategy() -> impl Strategy<Value = String> {
    prop::string::string_regex(r"[a-zA-Z_][a-zA-Z0-9_]*")
        .unwrap()
        .prop_filter("no reservado", |s| !RESERVADOS.contains(&s.as_str()))
}

fn entero_strategy() -> impl Strategy<Value = i64> {
    prop::num::i64::ANY.prop_filter("no negativos", |n| *n >= 0)
}

fn flotante_strategy() -> impl Strategy<Value = f64> {
    // La sintaxis SIL admite decimales, no notación exponencial.
    prop::num::f64::ANY.prop_filter("decimal finito", |f| {
        f.is_finite() && !format!("{f:?}").contains('e')
    })
}

fn texto_strategy() -> impl Strategy<Value = String> {
    prop::string::string_regex(r#"[^"\n\r]*"#).unwrap()
}

fn binop_opcion() -> impl Strategy<Value = BinOp> {
    prop::sample::select(vec![
        BinOp::Add,
        BinOp::Sub,
        BinOp::Mul,
        BinOp::Div,
        BinOp::Gt,
        BinOp::Lt,
        BinOp::Eq,
        BinOp::Ne,
        BinOp::Ge,
        BinOp::Le,
    ])
}

fn literal_strategy() -> impl Strategy<Value = Literal> {
    prop_oneof![
        entero_strategy().prop_map(Literal::Entero),
        flotante_strategy().prop_map(Literal::Flotante),
        texto_strategy().prop_map(Literal::Texto),
        prop::bool::ANY.prop_map(Literal::Booleano),
    ]
}

fn expr_strategy() -> impl Strategy<Value = Expr> {
    let hoja = prop_oneof![
        ident_strategy().prop_map(|s| Expr::Var(Ident {
            nombre: s,
            span: 0..0
        })),
        literal_strategy().prop_map(Expr::Lit),
    ];
    hoja.prop_recursive(3, 8, 2, |inner| {
        (binop_opcion(), inner.clone(), inner).prop_map(|(op, lhs, rhs)| Expr::BinOp {
            op,
            lhs: Box::new(lhs),
            rhs: Box::new(rhs),
            span: 0..0,
        })
    })
}

fn tipo_dato_strategy() -> impl Strategy<Value = TipoDato> {
    let leaf = prop_oneof![
        Just(TipoDato::Entero64),
        Just(TipoDato::Flotante64),
        Just(TipoDato::Booleano),
        Just(TipoDato::Texto),
        Just(TipoDato::CapacidadHardware),
        Just(TipoDato::Void),
        Just(TipoDato::USD),
        Just(TipoDato::EUR),
    ];

    leaf.prop_recursive(4, 8, 2, |inner| {
        prop_oneof![
            inner.clone().prop_map(|t| TipoDato::Lista(Box::new(t))),
            (inner.clone(), inner.clone())
                .prop_map(|(k, v)| TipoDato::Mapa(Box::new(k), Box::new(v))),
            inner.clone().prop_map(|t| TipoDato::Conjunto(Box::new(t))),
            prop::collection::vec(inner.clone(), 2..5).prop_map(TipoDato::Tupla),
            ident_strategy().prop_map(TipoDato::Nominal),
        ]
    })
}

fn permiso_strategy() -> impl Strategy<Value = PermisoCap> {
    prop::sample::select(vec![
        PermisoCap::LecturaArchivo,
        PermisoCap::EscrituraArchivo,
        PermisoCap::Red,
        PermisoCap::Ejecucion,
    ])
}

fn recurso_strategy() -> impl Strategy<Value = String> {
    "[a-z/][a-z0-9/.]{0,12}"
}

fn ident_node_strategy() -> impl Strategy<Value = Ident> {
    ident_strategy().prop_map(|nombre| Ident { nombre, span: 0..0 })
}

fn stmt_strategy() -> impl Strategy<Value = Stmt> {
    prop_oneof![
        expr_strategy().prop_map(|cond| Stmt::Verificar { cond, span: 0..0 }),
        expr_strategy().prop_map(|cond| Stmt::Asumir { cond, span: 0..0 }),
        expr_strategy().prop_map(|cond| Stmt::Demostrar { cond, span: 0..0 }),
        expr_strategy().prop_map(|cond| Stmt::InvarianteBucle { cond, span: 0..0 }),
        (
            permiso_strategy(),
            recurso_strategy(),
            prop::option::of(1u64..999_999_999_999u64),
            prop::option::of(ident_node_strategy()),
        )
            .prop_map(|(permiso, recurso, ttl_ns, guardar_como)| {
                Stmt::SolicitarCapacidad {
                    permiso,
                    recurso,
                    ttl_ns,
                    guardar_como,
                    span: 0..0,
                }
            }),
        ident_node_strategy().prop_map(|token| Stmt::ValidarCapacidad { token, span: 0..0 }),
        (expr_strategy(), ident_node_strategy()).prop_map(|(valor, canal)| Stmt::EnviarCanal {
            valor,
            canal,
            span: 0..0,
        }),
        (ident_node_strategy(), ident_node_strategy()).prop_map(|(canal, guardar_como)| {
            Stmt::RecibirCanal {
                canal,
                guardar_como,
                span: 0..0,
            }
        }),
        ident_node_strategy().prop_map(|tarea| Stmt::GenerarFibra { tarea, span: 0..0 }),
        (prop::num::u64::ANY, ident_node_strategy()).prop_map(|(capacidad, guardar_como)| {
            Stmt::CrearCanal {
                capacidad: Some(capacidad % 1000 + 1),
                guardar_como,
                span: 0..0,
            }
        }),
    ]
}

fn param_strategy() -> impl Strategy<Value = Param> {
    (ident_strategy(), tipo_dato_strategy()).prop_map(|(nombre, tipo)| Param {
        nombre: Ident { nombre, span: 0..0 },
        tipo,
    })
}

fn restriccion_valor_strategy() -> impl Strategy<Value = String> {
    prop_oneof![
        ident_strategy(),
        prop::num::u64::ANY.prop_map(|n| n.to_string()),
        prop::sample::select(vec![
            "verdadero".to_string(),
            "falso".to_string(),
            "nulo".to_string(),
        ]),
    ]
    .prop_filter("no parentesis", |s| !s.contains('(') && !s.contains(')'))
    .prop_filter("no empty", |s| !s.is_empty())
}

fn restriccion_strategy() -> impl Strategy<Value = Restriccion> {
    (ident_strategy(), restriccion_valor_strategy()).prop_map(|(clave, valor)| Restriccion {
        clave,
        valor,
        span: 0..0,
    })
}

fn cuerpo_strategy() -> impl Strategy<Value = Cuerpo> {
    (
        prop::collection::vec(stmt_strategy(), 1..5),
        prop::collection::vec(restriccion_strategy(), 0..1),
    )
        .prop_map(|(stmts, restricciones)| Cuerpo {
            stmts,
            restricciones,
        })
}

fn tarea_decl_strategy() -> impl Strategy<Value = TareaDecl> {
    (
        ident_strategy(),
        prop::collection::vec(param_strategy(), 0..4),
        prop::option::of(tipo_dato_strategy()),
        cuerpo_strategy(),
    )
        .prop_map(|(nombre, params, retorno, cuerpo)| TareaDecl {
            nombre: Ident { nombre, span: 0..0 },
            params,
            retorno,
            cuerpo,
            span: 0..0,
            precondiciones: Vec::new(),
            postcondiciones: Vec::new(),
        })
}

fn decl_strategy() -> impl Strategy<Value = Decl> {
    tarea_decl_strategy().prop_map(Decl::Tarea)
}

fn program_strategy() -> impl Strategy<Value = Program> {
    prop::collection::vec(decl_strategy(), 0..3).prop_map(|defs| Program { defs })
}

// =============================================================================
// Propiedades
// =============================================================================

proptest! {
    /// Propiedad: Reader es idempotente en átomos válidos
    #[test]
    fn reader_idempotente(input in ident_strategy()) {
        let sexps1 = silc_frontend::reader::leer(&input).unwrap();
        let sexps2 = silc_frontend::reader::leer(&input).unwrap();
        prop_assert_eq!(sexps1, sexps2);
    }

    /// Propiedad: Reader + AST Builder round-trip
    /// AST → S-exp source → parse → AST ≈ original (modulo spans)
    #[test]
    fn sexp_ast_roundtrip(ast in program_strategy()) {
        let source = ast_a_sexp_source(&ast);
        let parsed = parsear(&source);

        match parsed {
            Ok(program) => {
                prop_assert_eq!(program.defs.len(), ast.defs.len());
                for (orig, parsed_decl) in ast.defs.iter().zip(program.defs.iter()) {
                    prop_assert!(decls_equiv(orig, parsed_decl), "source: {source}\norig: {orig:?}\nparsed: {parsed_decl:?}");
                }
            }
            Err(e) => {
                prop_assert!(false, "Parse falló en AST válido generado: {:?}\nSource: {}", e, source);
            }
        }
    }

    /// Propiedad: AST generado es well-formed
    #[test]
    fn ast_well_formed(ast in program_strategy()) {
        for decl in &ast.defs {
            prop_assert!(decl_well_formed(decl));
        }
    }

    /// Propiedad: Tipos de dato son acíclicos y bien formados
    #[test]
    fn tipos_bien_formados(tipo in tipo_dato_strategy()) {
        prop_assert!(tipo_bien_formado(&tipo));
    }

    /// Propiedad: Serialización de AST a S-exp source es determinista
    #[test]
    fn serializacion_determinista(ast in program_strategy()) {
        let s1 = ast_a_sexp_source(&ast);
        let s2 = ast_a_sexp_source(&ast);
        prop_assert_eq!(s1, s2);
    }

    /// Propiedad: Reader no pierde formas en entrada válida
    #[test]
    fn reader_no_pierde_formas(input in ident_strategy()) {
        let sexps = silc_frontend::reader::leer(&input).unwrap();
        prop_assert!(!sexps.is_empty() || input.is_empty());
    }
}

/// Test unitario: reader/AST rechaza profundidad > 256
#[test]
fn parser_rechaza_expresion_profunda() {
    let depth = 300;
    let mut expr = "x".to_string();
    for _ in 0..depth {
        expr = format!("({expr})");
    }
    let source = format!("(task test (params (x i64)) (returns i64) (body (return {expr})))");
    let result = parsear(&source);
    assert!(result.is_err(), "Debería rechazar profundidad > 256");
    if let Err(e) = result {
        let msg = format!("{e:?}");
        assert!(
            msg.contains("ExpresionDemasiadoProfunda") || msg.contains("profund"),
            "Error debe ser por profundidad: {msg}"
        );
    }
}

// =============================================================================
// Helpers
// =============================================================================

fn ast_a_sexp_source(ast: &Program) -> String {
    let mut out = String::new();
    for decl in &ast.defs {
        FmtWrite::write_fmt(&mut out, format_args!("{}", decl_a_sexp_source(decl))).unwrap();
        out.push('\n');
    }
    out
}

fn decl_a_sexp_source(decl: &Decl) -> String {
    match decl {
        Decl::Tarea(t) => tarea_a_sexp_source(t),
        _ => "/* decl no soportado */".to_string(),
    }
}

fn tarea_a_sexp_source(t: &TareaDecl) -> String {
    let mut out = String::new();
    out.push_str("(task ");
    out.push_str(&t.nombre.nombre);

    // params: cada parámetro es una forma `(nombre tipo)`.
    out.push_str(" (params");
    for p in &t.params {
        out.push_str(&format!(
            " ({} {})",
            p.nombre.nombre,
            tipo_a_sexp_source(&p.tipo)
        ));
    }
    out.push(')');

    // returns
    if let Some(ret) = &t.retorno {
        out.push_str(" (returns ");
        out.push_str(&tipo_a_sexp_source(ret));
        out.push(')');
    }

    // body
    out.push_str(" (body");
    for stmt in &t.cuerpo.stmts {
        out.push(' ');
        out.push_str(&stmt_a_sexp_source(stmt));
    }
    if !t.cuerpo.restricciones.is_empty() {
        out.push_str(" (restrictions");
        for r in &t.cuerpo.restricciones {
            out.push_str(&format!(" ({} {})", r.clave, r.valor));
        }
        out.push(')');
    }
    out.push(')'); // close body
    out.push(')'); // close task
    out
}

fn stmt_a_sexp_source(stmt: &Stmt) -> String {
    match stmt {
        Stmt::Verificar { cond, .. } => format!("(assert {})", expr_a_sexp_source(cond)),
        Stmt::Asumir { cond, .. } => format!("(assume {})", expr_a_sexp_source(cond)),
        Stmt::Demostrar { cond, .. } => format!("(prove {})", expr_a_sexp_source(cond)),
        Stmt::InvarianteBucle { cond, .. } => format!("(invariant {})", expr_a_sexp_source(cond)),
        Stmt::Asignar {
            nombre,
            tipo,
            expr,
            mutable,
            ..
        } => {
            let head = if *mutable { "let-mut" } else { "let" };
            let mut s = format!("({} {}", head, nombre.nombre);
            if let Some(t) = tipo {
                write!(&mut s, " {}", tipo_a_sexp_source(t)).unwrap();
            }
            write!(&mut s, " {})", expr_a_sexp_source(expr)).unwrap();
            s
        }
        Stmt::Retornar { expr, .. } => {
            if let Some(e) = expr {
                format!("(return {})", expr_a_sexp_source(e))
            } else {
                "(return)".to_string()
            }
        }
        Stmt::SolicitarCapacidad {
            permiso,
            recurso,
            ttl_ns,
            guardar_como,
            ..
        } => {
            let p = match permiso {
                PermisoCap::LecturaArchivo => "lectura_archivo",
                PermisoCap::EscrituraArchivo => "escritura_archivo",
                PermisoCap::Red => "red",
                PermisoCap::Ejecucion => "ejecucion",
            };
            let mut s = format!("(request {} \"{}\"", p, recurso);
            if let Some(t) = ttl_ns {
                write!(&mut s, " (ttl {})", t).unwrap();
            }
            if let Some(n) = guardar_como {
                write!(&mut s, " (as {})", n.nombre).unwrap();
            }
            s.push(')');
            s
        }
        Stmt::ValidarCapacidad { token, .. } => {
            format!("(validate {})", token.nombre)
        }
        Stmt::EnviarCanal { valor, canal, .. } => {
            format!("(send {} {})", expr_a_sexp_source(valor), canal.nombre)
        }
        Stmt::RecibirCanal {
            canal,
            guardar_como,
            ..
        } => {
            format!("(recv {} {})", canal.nombre, guardar_como.nombre)
        }
        Stmt::GenerarFibra { tarea, .. } => {
            format!("(spawn {})", tarea.nombre)
        }
        Stmt::CrearCanal {
            capacidad,
            guardar_como,
            ..
        } => {
            let mut s = format!("(chan {})", guardar_como.nombre);
            if let Some(c) = capacidad {
                s = format!("(chan {} (capacity {}))", guardar_como.nombre, c);
            }
            s
        }
        Stmt::Yield { .. } => "(yield)".to_string(),
        Stmt::CerrarCanal { canal, .. } => {
            format!("(close-chan {})", canal.nombre)
        }
        Stmt::OperarIO {
            operacion,
            ruta,
            datos,
            capacidad,
            guardar_como,
            ..
        } => match operacion {
            OpIOStmt::LeerArchivo => format!(
                "(io-read \"{}\" {} {})",
                ruta,
                capacidad.nombre,
                guardar_como
                    .as_ref()
                    .map(|i| i.nombre.as_str())
                    .unwrap_or("_")
            ),
            OpIOStmt::EscribirArchivo => format!(
                "(io-write {} \"{}\" {})",
                datos.as_ref().map(expr_a_sexp_source).unwrap_or_default(),
                ruta,
                capacidad.nombre
            ),
            OpIOStmt::EnviarRed => format!(
                "(io-send {} \"{}\" {})",
                datos.as_ref().map(expr_a_sexp_source).unwrap_or_default(),
                ruta,
                capacidad.nombre
            ),
            OpIOStmt::RecibirRed => format!(
                "(io-recv \"{}\" {} {})",
                ruta,
                capacidad.nombre,
                guardar_como
                    .as_ref()
                    .map(|i| i.nombre.as_str())
                    .unwrap_or("_")
            ),
        },
        Stmt::Si {
            cond, cuerpo, sino, ..
        } => {
            let mut s = format!(
                "(if {} {}",
                expr_a_sexp_source(cond),
                cuerpo_a_sexp_source(cuerpo)
            );
            if let Some(sino) = sino {
                s.push_str(" (else ");
                s.push_str(&cuerpo_a_sexp_source(sino));
                s.push(')');
            }
            s.push(')');
            s
        }
        Stmt::Mientras { cond, cuerpo, .. } => {
            format!(
                "(while {} {})",
                expr_a_sexp_source(cond),
                cuerpo_a_sexp_source(cuerpo)
            )
        }
        Stmt::Para {
            variable,
            iterable,
            cuerpo,
            ..
        } => {
            format!(
                "(for {} {} {})",
                variable,
                expr_a_sexp_source(iterable),
                cuerpo_a_sexp_source(cuerpo)
            )
        }
    }
}

fn cuerpo_a_sexp_source(c: &Cuerpo) -> String {
    let mut s = "(body".to_string();
    for stmt in &c.stmts {
        s.push(' ');
        s.push_str(&stmt_a_sexp_source(stmt));
    }
    if !c.restricciones.is_empty() {
        s.push_str(" (restrictions");
        for r in &c.restricciones {
            s.push_str(&format!(" ({} {})", r.clave, r.valor));
        }
        s.push(')');
    }
    s.push(')');
    s
}

fn expr_a_sexp_source(expr: &Expr) -> String {
    match expr {
        Expr::Var(v) => v.nombre.clone(),
        Expr::Lit(l) => literal_a_sexp_source(l),
        Expr::BinOp { op, lhs, rhs, .. } => {
            let op_str = match op {
                BinOp::Add => "+",
                BinOp::Sub => "-",
                BinOp::Mul => "*",
                BinOp::Div => "/",
                BinOp::Gt => ">",
                BinOp::Lt => "<",
                BinOp::Eq => "==",
                BinOp::Ne => "!=",
                BinOp::Ge => ">=",
                BinOp::Le => "<=",
            };
            format!(
                "({} {} {})",
                op_str,
                expr_a_sexp_source(lhs),
                expr_a_sexp_source(rhs)
            )
        }
        Expr::AccesoProp { base, prop, .. } => {
            format!("(get {} {})", expr_a_sexp_source(base), prop.nombre)
        }
    }
}

fn literal_a_sexp_source(lit: &Literal) -> String {
    match lit {
        Literal::Entero(n) => n.to_string(),
        Literal::Flotante(f) => format!("{f:?}"),
        Literal::Texto(s) => {
            let escaped = s.replace('\\', "\\\\").replace('"', "\\\"");
            format!("\"{}\"", escaped)
        }
        Literal::Booleano(true) => "verdadero".to_string(),
        Literal::Booleano(false) => "falso".to_string(),
    }
}

fn tipo_a_sexp_source(t: &TipoDato) -> String {
    match t {
        TipoDato::Entero64 => "i64".to_string(),
        TipoDato::Flotante64 => "f64".to_string(),
        TipoDato::Booleano => "booleano".to_string(),
        TipoDato::Texto => "texto".to_string(),
        TipoDato::CapacidadHardware => "capacidad".to_string(),
        TipoDato::Void => "void".to_string(),
        TipoDato::USD => "USD".to_string(),
        TipoDato::EUR => "EUR".to_string(),
        TipoDato::Lista(t) => format!("(list {})", tipo_a_sexp_source(t)),
        TipoDato::Mapa(k, v) => {
            format!("(map {} {})", tipo_a_sexp_source(k), tipo_a_sexp_source(v))
        }
        TipoDato::Conjunto(t) => format!("(set {})", tipo_a_sexp_source(t)),
        TipoDato::Tupla(ts) => {
            let mut s = "(tuple".to_string();
            for t in ts {
                s.push(' ');
                s.push_str(&tipo_a_sexp_source(t));
            }
            s.push(')');
            s
        }
        TipoDato::Nominal(n) => n.clone(),
    }
}

fn decls_equiv(a: &Decl, b: &Decl) -> bool {
    match (a, b) {
        (Decl::Tarea(a), Decl::Tarea(b)) => tareas_equiv(a, b),
        _ => false,
    }
}

fn tareas_equiv(a: &TareaDecl, b: &TareaDecl) -> bool {
    a.nombre.nombre == b.nombre.nombre
        && a.params.len() == b.params.len()
        && a.params
            .iter()
            .zip(b.params.iter())
            .all(|(pa, pb)| pa.nombre.nombre == pb.nombre.nombre && pa.tipo == pb.tipo)
        && a.retorno == b.retorno
        && a.cuerpo.stmts.len() == b.cuerpo.stmts.len()
        && a.cuerpo
            .stmts
            .iter()
            .zip(b.cuerpo.stmts.iter())
            .all(|(sa, sb)| stmts_equiv(sa, sb))
}

fn stmts_equiv(a: &Stmt, b: &Stmt) -> bool {
    use std::mem::discriminant;
    discriminant(a) == discriminant(b)
        && match (a, b) {
            (Stmt::Verificar { cond: ca, .. }, Stmt::Verificar { cond: cb, .. }) => {
                exprs_equiv(ca, cb)
            }
            (Stmt::Asumir { cond: ca, .. }, Stmt::Asumir { cond: cb, .. }) => exprs_equiv(ca, cb),
            (Stmt::Demostrar { cond: ca, .. }, Stmt::Demostrar { cond: cb, .. }) => {
                exprs_equiv(ca, cb)
            }
            (Stmt::InvarianteBucle { cond: ca, .. }, Stmt::InvarianteBucle { cond: cb, .. }) => {
                exprs_equiv(ca, cb)
            }
            (
                Stmt::Asignar {
                    nombre: na,
                    tipo: ta,
                    expr: ea,
                    mutable: ma,
                    ..
                },
                Stmt::Asignar {
                    nombre: nb,
                    tipo: tb,
                    expr: eb,
                    mutable: mb,
                    ..
                },
            ) => na.nombre == nb.nombre && ta == tb && ea == eb && ma == mb,
            (Stmt::Retornar { expr: ea, .. }, Stmt::Retornar { expr: eb, .. }) => ea == eb,
            (
                Stmt::SolicitarCapacidad {
                    permiso: pa,
                    recurso: ra,
                    ttl_ns: ta,
                    guardar_como: ga,
                    ..
                },
                Stmt::SolicitarCapacidad {
                    permiso: pb,
                    recurso: rb,
                    ttl_ns: tb,
                    guardar_como: gb,
                    ..
                },
            ) => {
                pa == pb
                    && ra == rb
                    && ta == tb
                    && ga.as_ref().map(|i| &i.nombre) == gb.as_ref().map(|i| &i.nombre)
            }
            (
                Stmt::ValidarCapacidad { token: ta, .. },
                Stmt::ValidarCapacidad { token: tb, .. },
            ) => ta.nombre == tb.nombre,
            (
                Stmt::EnviarCanal {
                    valor: va,
                    canal: ca,
                    ..
                },
                Stmt::EnviarCanal {
                    valor: vb,
                    canal: cb,
                    ..
                },
            ) => exprs_equiv(va, vb) && ca.nombre == cb.nombre,
            (
                Stmt::RecibirCanal {
                    canal: ca,
                    guardar_como: ga,
                    ..
                },
                Stmt::RecibirCanal {
                    canal: cb,
                    guardar_como: gb,
                    ..
                },
            ) => ca.nombre == cb.nombre && ga.nombre == gb.nombre,
            (Stmt::GenerarFibra { tarea: ta, .. }, Stmt::GenerarFibra { tarea: tb, .. }) => {
                ta.nombre == tb.nombre
            }
            (
                Stmt::CrearCanal {
                    capacidad: ca,
                    guardar_como: ga,
                    ..
                },
                Stmt::CrearCanal {
                    capacidad: cb,
                    guardar_como: gb,
                    ..
                },
            ) => ca == cb && ga.nombre == gb.nombre,
            (
                Stmt::OperarIO {
                    operacion: oa,
                    ruta: ra,
                    datos: da,
                    capacidad: ca,
                    guardar_como: ga,
                    ..
                },
                Stmt::OperarIO {
                    operacion: ob,
                    ruta: rb,
                    datos: db,
                    capacidad: cb,
                    guardar_como: gb,
                    ..
                },
            ) => {
                oa == ob
                    && ra == rb
                    && match (da, db) {
                        (None, None) => true,
                        (Some(x), Some(y)) => exprs_equiv(x, y),
                        _ => false,
                    }
                    && ca.nombre == cb.nombre
                    && ga.as_ref().map(|i| &i.nombre) == gb.as_ref().map(|i| &i.nombre)
            }
            _ => false,
        }
}

fn exprs_equiv(a: &Expr, b: &Expr) -> bool {
    match (a, b) {
        (Expr::Var(va), Expr::Var(vb)) => va.nombre == vb.nombre,
        (Expr::Lit(la), Expr::Lit(lb)) => la == lb,
        (
            Expr::BinOp {
                op: oa,
                lhs: la,
                rhs: ra,
                ..
            },
            Expr::BinOp {
                op: ob,
                lhs: lb,
                rhs: rb,
                ..
            },
        ) => oa == ob && exprs_equiv(la, lb) && exprs_equiv(ra, rb),
        (
            Expr::AccesoProp {
                base: ba, prop: pa, ..
            },
            Expr::AccesoProp {
                base: bb, prop: pb, ..
            },
        ) => exprs_equiv(ba, bb) && pa.nombre == pb.nombre,
        _ => false,
    }
}

fn decl_well_formed(decl: &Decl) -> bool {
    match decl {
        Decl::Tarea(t) => tarea_well_formed(t),
        _ => true,
    }
}

fn tarea_well_formed(t: &TareaDecl) -> bool {
    !t.nombre.nombre.is_empty()
        && t.params.iter().all(|p| !p.nombre.nombre.is_empty())
        && t.cuerpo.stmts.iter().all(stmt_well_formed)
}

fn stmt_well_formed(stmt: &Stmt) -> bool {
    match stmt {
        Stmt::Verificar { cond, .. } | Stmt::Asumir { cond, .. } | Stmt::Demostrar { cond, .. } => {
            expr_well_formed(cond)
        }
        Stmt::InvarianteBucle { cond, .. } => expr_well_formed(cond),
        Stmt::Asignar { expr, .. } => expr_well_formed(expr),
        Stmt::Retornar { expr, .. } => expr.as_ref().is_none_or(expr_well_formed),
        Stmt::SolicitarCapacidad {
            recurso,
            guardar_como,
            ..
        } => !recurso.is_empty() && guardar_como.as_ref().is_none_or(|i| !i.nombre.is_empty()),
        Stmt::ValidarCapacidad { token, .. } => !token.nombre.is_empty(),
        Stmt::EnviarCanal { valor, canal, .. } => {
            expr_well_formed(valor) && !canal.nombre.is_empty()
        }
        Stmt::RecibirCanal {
            canal,
            guardar_como,
            ..
        } => !canal.nombre.is_empty() && !guardar_como.nombre.is_empty(),
        Stmt::GenerarFibra { tarea, .. } => !tarea.nombre.is_empty(),
        Stmt::Si { cond, .. } => expr_well_formed(cond),
        Stmt::Mientras { .. } => true,
        Stmt::Para { .. } => true,
        Stmt::CrearCanal { guardar_como, .. } => !guardar_como.nombre.is_empty(),
        Stmt::CerrarCanal { canal, .. } => !canal.nombre.is_empty(),
        Stmt::Yield { .. } => true,
        Stmt::OperarIO {
            ruta,
            datos,
            capacidad,
            guardar_como,
            ..
        } => {
            !ruta.is_empty()
                && datos.as_ref().is_none_or(expr_well_formed)
                && !capacidad.nombre.is_empty()
                && guardar_como.as_ref().is_none_or(|i| !i.nombre.is_empty())
        }
    }
}

fn expr_well_formed(expr: &Expr) -> bool {
    match expr {
        Expr::Var(v) => !v.nombre.is_empty(),
        Expr::Lit(_) => true,
        Expr::BinOp { lhs, rhs, .. } => expr_well_formed(lhs) && expr_well_formed(rhs),
        Expr::AccesoProp { base, .. } => expr_well_formed(base),
    }
}

fn tipo_bien_formado(tipo: &TipoDato) -> bool {
    match tipo {
        TipoDato::Lista(t) | TipoDato::Conjunto(t) => tipo_bien_formado(t),
        TipoDato::Mapa(k, v) => tipo_bien_formado(k) && tipo_bien_formado(v),
        TipoDato::Tupla(ts) => ts.iter().all(tipo_bien_formado),
        TipoDato::Nominal(n) => !n.is_empty(),
        _ => true,
    }
}
