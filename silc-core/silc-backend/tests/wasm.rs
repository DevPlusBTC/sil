//! R-06: el WASM emitido se ejecuta, no solo valida. Host `sil.memory` + WASI minimo.
//! Usa `node` (no `wasmtime`); si falta `node`, el test FALLA, no se salta.

use silc_backend::wasm;
use silc_causal_ir::lower::bajar_tarea;
use std::io::Write;
use std::process::Command;

#[test]
fn wasm_emitido_ejecuta_en_node() {
    let prog =
        silc_frontend::a_ast::parsear("(task principal (params) (returns i64) (body (return 0)))")
            .expect("parse OK");
    let silc_frontend::ast::Decl::Tarea(t) = &prog.defs[0] else {
        panic!("esperaba una tarea");
    };
    let tarea = bajar_tarea(t).expect("lower OK");
    let bytes = wasm::emitir(&tarea).expect("emitir wasm");

    let dir = std::env::temp_dir().join(format!("sil_r06_{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("mkdir");
    let wasm_path = dir.join("ok.wasm");
    std::fs::write(&wasm_path, &bytes).expect("write wasm");

    let script = dir.join("run.cjs");
    let js = r#"const fs=require('fs');
(async()=>{
 const bytes=fs.readFileSync(process.argv[2]);
 const memory=new WebAssembly.Memory({initial:1});
 const imports={ sil:{memory}, wasi_snapshot_preview1:{ proc_exit:()=>{}, fd_write:()=>0 } };
 const {instance}=await WebAssembly.instantiate(bytes,imports);
 const exp=instance.exports;
 const fn=exp.principal||exp._start;
 if(!fn){throw new Error('no principal');}
 console.log('RESULT='+fn());
})().catch(e=>{console.error('ERR='+e.message);process.exit(1);});
"#;
    let mut f = std::fs::File::create(&script).expect("create js");
    f.write_all(js.as_bytes()).expect("write js");

    let out = Command::new("node")
        .arg(&script)
        .arg(&wasm_path)
        .output()
        .expect("node requerido para R-06 (no se salta)");
    assert!(
        out.status.success(),
        "node fallo: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("RESULT=0"), "salida inesperada: {stdout}");
    let _ = std::fs::remove_dir_all(&dir);
}
