-- Publica a perna REST da telemetria no ORDS.
-- Rode conectado como o schema dono (ex.: CTT), o mesmo de 01-tabela.sql.
--
-- Cria (uma vez) o mapeamento REST do schema sob /ords/ctt/ e o modulo
-- telemetria com o handler POST /telemetria/lote, que recebe um array JSON de
-- mensagens do gateway e grava cada uma com MERGE (sem duplicar pelo id).

begin
  -- Remove o modulo se ja existir, para o script poder rodar de novo.
  begin
    ords.delete_module(p_module_name => 'telemetria');
  exception when others then null;
  end;

  -- Habilita REST no schema, mapeado em /ords/ctt/.
  ords.enable_schema(
    p_enabled             => true,
    p_schema              => user,
    p_url_mapping_type    => 'BASE_PATH',
    p_url_mapping_pattern => 'ctt',
    p_auto_rest_auth      => false);

  ords.define_module(
    p_module_name => 'telemetria',
    p_base_path   => '/telemetria/',
    p_status      => 'PUBLISHED');

  ords.define_template(
    p_module_name => 'telemetria',
    p_pattern     => 'lote');

  ords.define_handler(
    p_module_name => 'telemetria',
    p_pattern     => 'lote',
    p_method      => 'POST',
    p_source_type => ords.source_type_plsql,
    p_source      => q'~
      declare
        gravados number := 0;
      begin
        merge into telemetria d
        using (
          select * from json_table(:body format json, '$[*]'
            columns (
              id          varchar2(40)             path '$.id',
              equipamento varchar2(20)             path '$.equipamento',
              tipo        varchar2(20)             path '$.tipo',
              instante    timestamp with time zone path '$.instante',
              gateway     varchar2(40)             path '$.gateway',
              carga       clob format json path '$'
            )
          ) where id is not null
        ) s
        on (d.id = s.id)
        when not matched then
          insert (id, equipamento, tipo, instante, gateway, carga)
          values (s.id, s.equipamento, s.tipo, s.instante, s.gateway, s.carga);
        gravados := sql%rowcount;
        :status := 201;
        htp.print('{"gravados":' || gravados || '}');
      end;
    ~');

  commit;
end;
/
