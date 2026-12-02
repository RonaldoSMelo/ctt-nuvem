-- Tabela de telemetria da frente de colheita.
-- Rode conectado como o schema dono (ex.: CTT).
--
-- Uma linha por mensagem do gateway (resumo de janela ou evento). O id vem do
-- gateway (ex.: TB-01-R000001) e e a chave de deduplicacao: o POST faz MERGE
-- por ele, entao reenviar um lote nunca duplica.

create table telemetria (
  id           varchar2(40)  primary key,
  equipamento  varchar2(20)  not null,
  tipo         varchar2(20)  not null,
  instante     timestamp with time zone not null,
  gateway      varchar2(40),
  carga        clob,
  recebido_em  timestamp default systimestamp not null,
  constraint carga_e_json check (carga is json)
);

-- Consulta tipica: linha do tempo de um equipamento.
create index telemetria_equip_inst on telemetria (equipamento, instante);
