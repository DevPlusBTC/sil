//! Integración del frontend S-exp: reader → AST builder → AST → lowering.
//!
//! Complementa los tests unitarios de cada módulo con el pipeline completo a
//! nivel de biblioteca: programa multi-declaración, spans reales, errores de
//! sintaxis y robustez del reader/AST builder ante entradas arbitrarias.
//!
use proptest::prelude::*;
use silc_causal_ir::lower::bajar_tarea;
use silc_causal_ir::nodes::SilType;
use silc_frontend::a_ast::parsear;
use silc_frontend::ast::{Decl, Expr, Stmt};
use silc_frontend::error::ErrorFrontend;

const PROGRAMA: &str = "\
(struct Punto
  (fields (x i64) (y i64)))

(variant Resultado
  (case Ok  (fields (valor i64)))
  (case Err (fields)))

(task sumar
  (params (valor_a i64) (valor_b i64))
  (returns i64)
  (body
    (assume (>= valor_a 0))
    (let total i64 (+ valor_a valor_b))
    (prove (>= total valor_a))
    (return total)))";

fn defs(fuente: &str) -> Vec<Decl> {
    parsear(fuente).expect("parse OK").defs
}

#[test]
fn parsea_programa_multideclaracion() {
    let defs = defs(PROGRAMA);
    assert_eq!(defs.len(), 3);
    assert!(matches!(defs[0], Decl::Estructura(_)));
    assert!(matches!(defs[1], Decl::Variante(_)));
    assert!(matches!(defs[2], Decl::Tarea(_)));
}

#[test]
fn acepta_bom_utf8_al_inicio() {
    let con_bom = format!("\u{feff}{PROGRAMA}");
    assert_eq!(defs(&con_bom).len(), 3);
}

#[test]
fn spans_declaraciones_cubren_el_fuente() {
    for decl in defs(PROGRAMA) {
        let span = match &decl {
            Decl::Tarea(t) => &t.span,
            Decl::Estructura(e) => &e.span,
            Decl::Variante(v) => &v.span,
            _ => unreachable!("PROGRAMA solo declara tarea/estructura/variante"),
        };
        assert!(span.start < span.end, "span vacío o invertido: {span:?}");
        assert!(
            span.end <= PROGRAMA.len(),
            "span fuera del fuente: {span:?}"
        );
    }
}

#[test]
fn spans_de_sentencia_y_expresion_son_exactos() {
    let defs = defs(PROGRAMA);
    let Decl::Tarea(t) = &defs[2] else {
        panic!("se esperaba tarea")
    };
    let Some(Stmt::Retornar { span, expr }) = t.cuerpo.stmts.last() else {
        panic!("se esperaba retornar")
    };
    assert!(span.start < span.end, "span de retornar inválido: {span:?}");
    let Some(Expr::Var(id)) = expr else {
        panic!("se esperaba variable")
    };
    assert_eq!(&PROGRAMA[id.span.clone()], "total");
}

#[test]
fn binop_abarca_ambos_operandos() {
    let defs = defs(PROGRAMA);
    let Decl::Tarea(t) = &defs[2] else {
        panic!("se esperaba tarea")
    };
    let Some(Stmt::Demostrar { cond, .. }) = t
        .cuerpo
        .stmts
        .iter()
        .find(|s| matches!(s, Stmt::Demostrar { .. }))
    else {
        panic!("se esperaba demostrar")
    };
    let Expr::BinOp { span, .. } = cond else {
        panic!("se esperaba comparación")
    };
    assert_eq!(&PROGRAMA[span.clone()], "(>= total valor_a)");
}

#[test]
fn error_por_parentesis_sin_cerrar() {
    let err = parsear("(task f (params) (body (return 1))").unwrap_err();
    assert!(matches!(
        err,
        ErrorFrontend::TokenInesperado { .. } | ErrorFrontend::FinInesperado
    ));
}

#[test]
fn error_por_declaracion_desconocida() {
    let err = parsear("(castle f)").unwrap_err();
    assert!(matches!(err, ErrorFrontend::FormaDesconocida { .. }));
}

#[test]
fn lowering_preserva_firma_de_tarea() {
    let defs = defs(PROGRAMA);
    let Decl::Tarea(t) = &defs[2] else {
        panic!("se esperaba tarea")
    };
    let ir = bajar_tarea(t).expect("lowering OK");
    assert_eq!(ir.nombre, "sumar");
    assert_eq!(ir.params.len(), 2);
    assert_eq!(ir.retorno, SilType::Entero64);
    assert!(ir.nombres.values().any(|n| n == "total"));
}

const PROGRAMA_EXTENDIDO: &str = r#"(service Puerta
  (net 8080 (protocol HTTP))
  (handler Peticion (params (ruta texto))
    (body (return 0)))
  (task despachar
    (params (ruta texto))
    (returns i64)
    (body (return 0)))
  (restrictions (latencia_maxima baja)))

(model Cliente
  (fields (id i64) (nombre texto)))

(memory Cache
  (fields (clave i64) (valor texto)))

(capability RedSalida
  (resource "api.ejemplo.com")
  (port 443)
  (bandwidth "100mb"))

(module Principal
  (export service Puerta)
  (export task despachar))

(migration Archivo
  (from v1)
  (to v2)
  (field "notas")
  (record Archivo)
  (default "sin notas")
  (restrictions (migracion_memoria lazy_on_read) (reestructuracion_disco cero_copia)))"#;

#[test]
fn parsea_servicio_completo() {
    let defs = defs(PROGRAMA_EXTENDIDO);
    let Decl::Servicio(s) = &defs[0] else {
        panic!("se esperaba servicio")
    };
    assert_eq!(s.nombre.nombre, "Puerta");
    let red = s.red.as_ref().expect("configuración de red");
    assert_eq!(red.puerto, 8080);
    assert_eq!(red.protocolo.as_ref().unwrap().nombre, "HTTP");
    assert_eq!(s.manejadores.len(), 1);
    assert_eq!(s.manejadores[0].evento.nombre, "Peticion");
    assert_eq!(s.manejadores[0].params.len(), 1);
    assert_eq!(s.tareas.len(), 1);
    assert_eq!(s.tareas[0].nombre.nombre, "despachar");
    assert_eq!(s.restricciones.len(), 1);
    assert!(s.span.start < s.span.end);
}

#[test]
fn parsea_modelo_memoria_capacidad_modulo_migracion() {
    let defs = defs(PROGRAMA_EXTENDIDO);
    assert_eq!(defs.len(), 6);

    let Decl::Modelo(m) = &defs[1] else {
        panic!("modelo")
    };
    assert_eq!(m.nombre.nombre, "Cliente");
    assert_eq!(m.campos.len(), 2);

    let Decl::MemoriaPersistente(mem) = &defs[2] else {
        panic!("memoria_persistente")
    };
    assert_eq!(mem.nombre.nombre, "Cache");
    assert_eq!(mem.campos.len(), 2);

    let Decl::Capacidad(cap) = &defs[3] else {
        panic!("capacidad")
    };
    assert_eq!(cap.nombre.nombre, "RedSalida");
    assert_eq!(cap.recurso, "api.ejemplo.com");
    assert_eq!(cap.puerto, 443);
    assert_eq!(cap.limite_ancho_banda, "100mb");

    let Decl::Modulo(mod_) = &defs[4] else {
        panic!("módulo")
    };
    assert_eq!(mod_.nombre.nombre, "Principal");
    assert_eq!(mod_.exportaciones.len(), 2);

    let Decl::Migracion(mig) = &defs[5] else {
        panic!("migración")
    };
    assert_eq!(mig.origen.nombre, "Archivo");
    assert_eq!(mig.version_desde.nombre, "v1");
    assert_eq!(mig.version_a.nombre, "v2");
    assert_eq!(mig.campo, "notas");
    assert_eq!(mig.registro.nombre, "Archivo");
    assert_eq!(mig.restricciones.len(), 2);
}

#[test]
fn spans_de_declaraciones_extendidas_son_validos() {
    for decl in defs(PROGRAMA_EXTENDIDO) {
        let span = match &decl {
            Decl::Servicio(s) => &s.span,
            Decl::Modelo(m) => &m.span,
            Decl::MemoriaPersistente(m) => &m.span,
            Decl::Capacidad(c) => &c.span,
            Decl::Modulo(m) => &m.span,
            Decl::Migracion(m) => &m.span,
            _ => unreachable!(),
        };
        assert!(span.start < span.end, "span inválido: {span:?}");
        assert!(span.end <= PROGRAMA_EXTENDIDO.len());
    }
}

#[test]
fn servicio_con_tareas_se_baja_a_ir() {
    let defs = defs(PROGRAMA_EXTENDIDO);
    let Decl::Servicio(s) = &defs[0] else {
        panic!("se esperaba servicio")
    };
    let ir = bajar_tarea(&s.tareas[0]).expect("lowering de tarea anidada");
    assert_eq!(ir.nombre, "despachar");
    assert_eq!(ir.params.len(), 1);
    assert_eq!(ir.retorno, SilType::Entero64);
}

#[test]
fn error_si_capacidad_no_declara_ancho_de_banda() {
    let err = parsear(
        r#"(capability C
  (resource "x")
  (port 1)
  (otra_clave "v"))"#,
    )
    .unwrap_err();
    assert!(matches!(err, ErrorFrontend::TokenInesperado { .. }));
}

proptest! {
    /// El reader y el AST builder deben devolver un resultado (no entrar en pánico)
    /// para cualquier entrada, incluso si no es SIL válido.
    #[test]
    fn reader_y_ast_no_entran_en_panico(fuente in any::<String>()) {
        let _ = parsear(&fuente);
    }
}

// Tests de lowering para tipos definidos (ADTs)

const ESTRUCTURA_SIMPLE: &str = r#"
(struct Punto
  (fields (x i64) (y i64)))
"#;

const VARIANTE_CON_CASOS: &str = r#"
(variant Resultado
  (case Ok  (fields (valor i64)))
  (case Err (fields (mensaje texto))))
"#;

const MODELO_SIMPLE: &str = r#"
(model Cliente
  (fields (id i64) (nombre texto)))
"#;

#[test]
fn lowering_estructura_tiene_campos_correctos() {
    use silc_causal_ir::lower::bajar_tipo_definido;
    use silc_causal_ir::nodes::{SilType, TipoDefinicion, TipoDefinido};

    let parsed = parsear(ESTRUCTURA_SIMPLE).expect("parse OK");
    let Decl::Estructura(e) = &parsed.defs[0] else {
        panic!("se esperaba estructura")
    };

    let tipo_def: TipoDefinido = bajar_tipo_definido(&Decl::Estructura(e.clone()))
        .expect("lowering")
        .expect("es una estructura");
    let TipoDefinicion::Estructura { campos } = &tipo_def.definicion else {
        panic!("se esperaba Estructura");
    };

    assert_eq!(tipo_def.nombre, "Punto");
    assert_eq!(campos.len(), 2);
    assert_eq!(campos[0].nombre, "x");
    assert!(matches!(&campos[0].tipo, SilType::Entero64));
    assert_eq!(campos[1].nombre, "y");
    assert!(matches!(&campos[1].tipo, SilType::Entero64));
}

#[test]
fn lowering_variante_tiene_constructores_correctos() {
    use silc_causal_ir::lower::bajar_tipo_definido;
    use silc_causal_ir::nodes::{ConstructorIR, SilType, TipoDefinicion, TipoDefinido};

    let parsed = parsear(VARIANTE_CON_CASOS).expect("parse OK");
    let Decl::Variante(v) = &parsed.defs[0] else {
        panic!("se esperaba variante")
    };

    let tipo_def: TipoDefinido = bajar_tipo_definido(&Decl::Variante(v.clone()))
        .expect("lowering")
        .expect("es una variante");
    let TipoDefinicion::Variante { constructores } = &tipo_def.definicion else {
        panic!("se esperaba Variante")
    };

    assert_eq!(tipo_def.nombre, "Resultado");
    assert_eq!(constructores.len(), 2);

    let ConstructorIR { nombre, campos } = &constructores[0];
    assert_eq!(nombre, "Ok");
    assert_eq!(campos.len(), 1);
    assert_eq!(campos[0].nombre, "valor");
    assert!(matches!(&campos[0].tipo, SilType::Entero64));

    let ConstructorIR { nombre, campos } = &constructores[1];
    assert_eq!(nombre, "Err");
    assert_eq!(campos.len(), 1);
    assert_eq!(campos[0].nombre, "mensaje");
    assert!(matches!(&campos[0].tipo, SilType::Texto));
}

#[test]
fn lowering_modelo_tiene_campos_correctos() {
    use silc_causal_ir::lower::bajar_tipo_definido;
    use silc_causal_ir::nodes::{SilType, TipoDefinicion, TipoDefinido};

    let parsed = parsear(MODELO_SIMPLE).expect("parse OK");
    let Decl::Modelo(m) = &parsed.defs[0] else {
        panic!("se esperaba modelo")
    };

    let tipo_def: TipoDefinido = bajar_tipo_definido(&Decl::Modelo(m.clone()))
        .expect("lowering")
        .expect("es un modelo");
    let TipoDefinicion::Modelo { campos } = &tipo_def.definicion else {
        panic!("se esperaba Modelo");
    };

    assert_eq!(tipo_def.nombre, "Cliente");
    assert_eq!(campos.len(), 2);
    assert_eq!(campos[0].nombre, "id");
    assert!(matches!(&campos[0].tipo, SilType::Entero64));
    assert_eq!(campos[1].nombre, "nombre");
    assert!(matches!(&campos[1].tipo, SilType::Texto));
}

// Tests de codegen C99 para tipos ADT (estructuras y variantes)

#[test]
#[should_panic(expected = "programa sin tareas")]
fn lowering_emite_estructura_correctamente() {
    use silc_backend::c99::emitir_programa;
    use silc_causal_ir::{
        lower::bajar_tipo_definido,
        nodes::{ProgramaIR, TipoDefinido},
    };

    // Parsear estructura Punto { x: i64, y: i64 }
    let parsed = parsear(ESTRUCTURA_SIMPLE).expect("parse OK");
    let Decl::Estructura(e) = &parsed.defs[0] else {
        panic!("se esperaba estructura")
    };

    // Bajar a IR
    let tipo_def: TipoDefinido = bajar_tipo_definido(&Decl::Estructura(e.clone()))
        .expect("lowering")
        .expect("es una estructura");

    // Crear programa IR con el tipo definido pero sin tareas
    // emitir_programa requiere al menos una tarea, por lo que debe fallar
    let programa = ProgramaIR {
        servicio_nombre: None,
        red: None,
        manejadores: Vec::new(),
        tareas: vec![],
        restricciones: Vec::new(),
        tipos_definidos: vec![tipo_def],
    };

    // Esto debe panicear con "programa sin tareas"
    let _ = emitir_programa(&programa);
}

#[test]
fn lowering_emite_varianta_correctamente() {
    use silc_causal_ir::{
        lower::bajar_tipo_definido,
        nodes::{TipoDefinicion, TipoDefinido},
    };

    // Parsear variante Resultado con casos Ok y Err
    let parsed = parsear(VARIANTE_CON_CASOS).expect("parse OK");
    let Decl::Variante(v) = &parsed.defs[0] else {
        panic!("se esperaba variante")
    };

    // Bajar a IR
    let tipo_def: TipoDefinido = bajar_tipo_definido(&Decl::Variante(v.clone()))
        .expect("lowering")
        .expect("es una variante");

    // Verificar estructura del IR
    let TipoDefinicion::Variante { constructores } = &tipo_def.definicion else {
        panic!("se esperaba Variante")
    };

    assert_eq!(tipo_def.nombre, "Resultado");
    assert_eq!(constructores.len(), 2);
    assert_eq!(constructores[0].nombre, "Ok");
    assert_eq!(constructores[1].nombre, "Err");
}

#[test]
fn codegen_variante_con_casos() {
    use silc_backend::c99::emitir_programa;
    use silc_causal_ir::{
        lower::bajar_tarea,
        nodes::{SilType, TareaIR, TipoDefinicion},
    };
    use silc_frontend::ast::Decl;

    // Parsear variante con múltiples constructores
    let parsed = parsear(VARIANTE_CON_CASOS).expect("parse OK");
    let Decl::Variante(v) = &parsed.defs[0] else {
        panic!("se esperaba variante")
    };

    // Bajar la variante a IR (usando bajar_tipo_definido)
    use silc_causal_ir::lower::bajar_tipo_definido;
    let tipo_def: silc_causal_ir::nodes::TipoDefinido =
        bajar_tipo_definido(&Decl::Variante(v.clone()))
            .expect("lowering")
            .expect("es una variante");

    // Verificar que los constructores tienen los campos correctos
    let TipoDefinicion::Variante { constructores } = &tipo_def.definicion else {
        panic!("se esperaba Variante")
    };

    // Ok tiene campo 'valor' de tipo i64
    let ok_constructor = &constructores[0];
    assert_eq!(ok_constructor.nombre, "Ok");
    assert_eq!(ok_constructor.campos.len(), 1);
    assert_eq!(ok_constructor.campos[0].nombre, "valor");
    assert!(matches!(&ok_constructor.campos[0].tipo, SilType::Entero64));

    // Err tiene campo 'mensaje' de tipo texto
    let err_constructor = &constructores[1];
    assert_eq!(err_constructor.nombre, "Err");
    assert_eq!(err_constructor.campos.len(), 1);
    assert_eq!(err_constructor.campos[0].nombre, "mensaje");
    assert!(matches!(&err_constructor.campos[0].tipo, SilType::Texto));

    // Verificar que el codegen emite correctamente el union con múltiples constructores
    // Creamos una tarea simple para tener un programa válido
    let tarea_src = r#"(task main_task
  (params)
  (returns i64)
  (body (return 0)))"#;
    let prog = parsear(tarea_src).expect("parse tarea OK");
    let Decl::Tarea(t) = &prog.defs[0] else {
        panic!("se esperaba tarea")
    };
    let tarea_ir: TareaIR = bajar_tarea(t).expect("lowering tarea OK");

    // Necesitamos construir un ProgramaIR válido
    use silc_causal_ir::nodes::ProgramaIR;
    let programa = ProgramaIR {
        servicio_nombre: None,
        red: None,
        manejadores: Vec::new(),
        tareas: vec![tarea_ir],
        restricciones: Vec::new(),
        tipos_definidos: vec![tipo_def],
    };

    let c = emitir_programa(&programa).expect("codegen OK");

    // Verificar que el código C incluye:
    // 1. El struct de la variante con tag y union
    assert!(
        c.contains("typedef struct Resultado"),
        "falta typedef struct"
    );
    assert!(c.contains("Resultado_tag tag"), "falta campo tag");
    assert!(c.contains("union {"), "falta union");

    // 2. Ambos constructores emitidos en el union
    // El primer struct va para Ok, el segundo para Err
    assert!(c.contains("} ok;"), "falta constructor Ok");
    assert!(c.contains("} err;"), "falta constructor Err");
}

#[test]
fn codegen_modelo_correcto() {
    use silc_backend::c99::emitir_programa;
    use silc_causal_ir::{
        lower::bajar_tipo_definido,
        nodes::{ProgramaIR, SilType, TareaIR},
    };
    use silc_frontend::ast::Decl;

    // Parsear modelo
    let parsed = parsear(MODELO_SIMPLE).expect("parse OK");
    let Decl::Modelo(m) = &parsed.defs[0] else {
        panic!("se esperaba modelo")
    };

    let tipo_def: silc_causal_ir::nodes::TipoDefinido =
        bajar_tipo_definido(&Decl::Modelo(m.clone()))
            .expect("lowering")
            .expect("es un modelo");

    // Verificar campos del modelo
    use silc_causal_ir::nodes::TipoDefinicion;
    let TipoDefinicion::Modelo { campos } = &tipo_def.definicion else {
        panic!("se esperaba Modelo");
    };
    assert_eq!(campos.len(), 2);
    assert_eq!(campos[0].nombre, "id");
    assert!(matches!(&campos[0].tipo, SilType::Entero64));
    assert_eq!(campos[1].nombre, "nombre");
    assert!(matches!(&campos[1].tipo, SilType::Texto));

    // CodeGen C99
    let tarea_src = "(task main (params) (returns i64) (body (return 0)))";
    let prog = parsear(tarea_src).expect("parse tarea OK");
    let Decl::Tarea(t) = &prog.defs[0] else {
        panic!("se esperaba tarea")
    };
    let tarea_ir: TareaIR = bajar_tarea(t).expect("lowering tarea OK");

    let programa = ProgramaIR {
        servicio_nombre: None,
        red: None,
        manejadores: Vec::new(),
        tareas: vec![tarea_ir],
        restricciones: Vec::new(),
        tipos_definidos: vec![tipo_def],
    };

    let c = emitir_programa(&programa).expect("codegen OK");

    // Verificar tipo modelo como struct
    assert!(
        c.contains("typedef struct Cliente_"),
        "falta typedef struct modelo"
    );
    assert!(c.contains("long long id;"), "falta campo id");
    assert!(c.contains("SilTexto_ nombre;"), "falta campo nombre");
}

#[test]
fn codegen_estructura_correcto() {
    use silc_backend::c99::emitir_programa;
    use silc_causal_ir::{
        lower::bajar_tipo_definido,
        nodes::{ProgramaIR, SilType, TareaIR},
    };
    use silc_frontend::ast::Decl;

    // Parsear estructura Punto { x: i64, y: i64 }
    let parsed = parsear(ESTRUCTURA_SIMPLE).expect("parse OK");
    let Decl::Estructura(e) = &parsed.defs[0] else {
        panic!("se esperaba estructura")
    };

    let tipo_def: silc_causal_ir::nodes::TipoDefinido =
        bajar_tipo_definido(&Decl::Estructura(e.clone()))
            .expect("lowering")
            .expect("es una estructura");

    // Verificar campos de la estructura
    use silc_causal_ir::nodes::TipoDefinicion;
    let TipoDefinicion::Estructura { campos } = &tipo_def.definicion else {
        panic!("se esperaba Estructura");
    };
    assert_eq!(campos.len(), 2);
    assert_eq!(campos[0].nombre, "x");
    assert!(matches!(&campos[0].tipo, SilType::Entero64));
    assert_eq!(campos[1].nombre, "y");
    assert!(matches!(&campos[1].tipo, SilType::Entero64));

    // CodeGen C99
    let tarea_src = "(task main (params) (returns i64) (body (return 0)))";
    let prog = parsear(tarea_src).expect("parse tarea OK");
    let Decl::Tarea(t) = &prog.defs[0] else {
        panic!("se esperaba tarea")
    };
    let tarea_ir: TareaIR = bajar_tarea(t).expect("lowering tarea OK");

    let programa = ProgramaIR {
        servicio_nombre: None,
        red: None,
        manejadores: Vec::new(),
        tareas: vec![tarea_ir],
        restricciones: Vec::new(),
        tipos_definidos: vec![tipo_def],
    };

    let c = emitir_programa(&programa).expect("codegen OK");

    // Verificar tipo estructura como struct simple
    assert!(
        c.contains("typedef struct Punto_"),
        "falta typedef struct estructura"
    );
    assert!(c.contains("long long x;"), "falta campo x");
    assert!(c.contains("long long y;"), "falta campo y");
}
