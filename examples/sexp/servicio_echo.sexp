; Servicio echo simple: escucha en puerto 8080 y devuelve lo que recibe

(service echo
  (net 8080 (protocol tcp))

  (handler conexion_nueva (params (conn SilConexion))
    (body
      (assume verdadero)
      (return 0)))

  (task main (params) (returns i64) (body (return 0))))