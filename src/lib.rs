//! Biblioteca do ctt-nuvem: o contrato do frame de telemetria do equipamento
//! (BLUE TELEMATICS WIFI-BLE-4G) e a estrutura de sinais decodificados.
//!
//! Tanto o `aparelho` (que monta o frame) quanto o `bordo` (que decodifica)
//! usam os mesmos módulos daqui, para que a codificação e a decodificação
//! fiquem sempre simétricas.

pub mod frame;
pub mod simulador;
pub mod sinais;
