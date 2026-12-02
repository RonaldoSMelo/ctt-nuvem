-- Views que achatam os SINAIS CRUS do frame do equipamento (BLUE TELEMATICS)
-- e DERIVAM os KPIs da operacao de CTT. Rode como o schema dono (CTT), depois
-- de 01-tabela.sql.
--
-- IMPORTANTE: o rastreador entrega so sinais crus (CAN/J1939 + GPS + horimetros).
-- Ele NAO mede tonelada, produtividade (t/h), perda, impureza, peso de cacamba
-- nem "fila" — esses viriam de balanca/monitor de produtividade. Por isso os
-- KPIs abaixo usam SO o que o frame permite: utilizacao, % em corte, ocioso com
-- motor ligado, consumo (L/h), uso do piloto, horimetros e deslocamento.
--
-- A coluna `carga` guarda o envelope inteiro; por isso os campos ficam em
-- `$.carga.*`. O tipo e derivado do prefixo do codigo (CL/TB/CA).

create or replace view v_telemetria_live as
select
  equipamento,
  case substr(equipamento, 1, 2)
    when 'CL' then 'colhedora'
    when 'TB' then 'transbordo'
    when 'CA' then 'caminhao'
    else 'outro'
  end                                                                    as tipo_equip,
  instante,
  gateway,
  json_value(carga, '$.carga.estado')                                    as estado,
  json_value(carga, '$.carga.em_operacao')                               as em_operacao,
  json_value(carga, '$.carga.motor')                                     as motor,
  json_value(carga, '$.carga.velocidade_kmh'      returning number)      as velocidade_kmh,
  json_value(carga, '$.carga.rpm'                 returning number)      as rpm,
  json_value(carga, '$.carga.carga_motor_pct'     returning number)      as carga_motor_pct,
  json_value(carga, '$.carga.temp_agua_c'         returning number)      as temp_agua_c,
  json_value(carga, '$.carga.vazao_combustivel_lh' returning number)     as vazao_lh,
  json_value(carga, '$.carga.nivel_combustivel_pct' returning number)    as combustivel_pct,
  json_value(carga, '$.carga.bateria_v'           returning number)      as bateria_v,
  json_value(carga, '$.carga.odometro_km'         returning number)      as odometro_km,
  json_value(carga, '$.carga.horimetro_motor_h'   returning number)      as horimetro_motor_h,
  -- cana (so preenchido na colhedora)
  json_value(carga, '$.carga.corte_base')                                as corte_base,
  json_value(carga, '$.carga.piloto_auto')                               as piloto_auto,
  json_value(carga, '$.carga.pressao_corte_base_bar' returning number)   as pressao_corte_base_bar,
  json_value(carga, '$.carga.pressao_picador_bar' returning number)      as pressao_picador_bar,
  json_value(carga, '$.carga.vel_extrator_rpm'    returning number)      as vel_extrator_rpm,
  json_value(carga, '$.carga.altura_implemento_pct' returning number)    as altura_implemento_pct,
  json_value(carga, '$.carga.horimetro_elevador_h' returning number)     as horimetro_elevador_h,
  json_value(carga, '$.carga.horimetro_piloto_h'  returning number)      as horimetro_piloto_h,
  -- GPS / sinal
  json_value(carga, '$.carga.latitude'            returning number)      as latitude,
  json_value(carga, '$.carga.longitude'           returning number)      as longitude,
  json_value(carga, '$.carga.sinal_dbm'           returning number)      as sinal_dbm,
  -- derivados instantaneos
  case when json_value(carga, '$.carga.corte_base') = 'LIGADO'
            and json_value(carga, '$.carga.velocidade_kmh' returning number) > 0.3
       then 1 else 0 end                                                 as em_corte,
  case when json_value(carga, '$.carga.motor') = 'LIGADO'
            and json_value(carga, '$.carga.velocidade_kmh' returning number) < 0.5
       then 1 else 0 end                                                 as ocioso_motor_ligado,
  recebido_em,
  id
from telemetria;

-- Ultima leitura de cada equipamento (para os cartoes de status na pagina).
create or replace view v_telemetria_ultima as
select *
from (
  select t.*,
         row_number() over (partition by equipamento order by instante desc) rn
  from v_telemetria_live t
)
where rn = 1;

-- KPIs derivados por equipamento. As leituras so chegam com motor ligado
-- (regra "so grava em operacao"), entao COUNT(*) ~= tempo em operacao.

-- Colhedora: eficacia/eficiencia da colheita.
create or replace view v_kpi_colhedora as
select
  equipamento,
  count(*)                                                               as leituras_operacao,
  round(100 * sum(em_corte) / nullif(count(*), 0), 1)                    as pct_tempo_em_corte,
  round(avg(case when em_corte = 1 then velocidade_kmh end), 1)          as vel_media_corte_kmh,
  round(avg(vazao_lh), 1)                                                as consumo_medio_lh,
  round(100 * sum(case when piloto_auto = 'LIGADO' then 1 else 0 end)
            / nullif(count(*), 0), 1)                                    as uso_piloto_pct,
  round(max(horimetro_motor_h)    - min(horimetro_motor_h), 2)           as horas_motor,
  round(max(horimetro_elevador_h) - min(horimetro_elevador_h), 2)        as horas_elevador,
  round(max(horimetro_piloto_h)   - min(horimetro_piloto_h), 2)          as horas_piloto
from v_telemetria_live
where tipo_equip = 'colhedora'
group by equipamento;

-- Transbordo: quanto roda vs quanto fica ocioso com motor ligado.
create or replace view v_kpi_transbordo as
select
  equipamento,
  count(*)                                                               as leituras_operacao,
  round(100 * sum(case when velocidade_kmh > 1 then 1 else 0 end)
            / nullif(count(*), 0), 1)                                    as pct_em_movimento,
  round(100 * sum(ocioso_motor_ligado) / nullif(count(*), 0), 1)         as pct_ocioso_motor_ligado,
  round(avg(vazao_lh), 1)                                                as consumo_medio_lh,
  round(max(odometro_km) - min(odometro_km), 1)                          as km_rodados,
  round(max(horimetro_motor_h) - min(horimetro_motor_h), 2)             as horas_motor
from v_telemetria_live
where tipo_equip = 'transbordo'
group by equipamento;

-- Caminhao: viagem vs parado com motor ligado (proxy de fila/espera na usina).
create or replace view v_kpi_caminhao as
select
  equipamento,
  count(*)                                                               as leituras_operacao,
  round(100 * sum(case when velocidade_kmh > 1 then 1 else 0 end)
            / nullif(count(*), 0), 1)                                    as pct_em_viagem,
  round(100 * sum(ocioso_motor_ligado) / nullif(count(*), 0), 1)         as pct_parado_motor_ligado,
  round(avg(vazao_lh), 1)                                                as consumo_medio_lh,
  round(max(odometro_km) - min(odometro_km), 1)                          as km_rodados,
  round(max(horimetro_motor_h) - min(horimetro_motor_h), 2)             as horas_motor
from v_telemetria_live
where tipo_equip = 'caminhao'
group by equipamento;
