// Public entry for the MetaTrader 5 data provider, published as the
// `vela/providers/mt5` subpath. It reads from a terminal running the VelaBridge
// Expert Advisor, through the bridge built into Vela Desktop. Mt5Trading places orders over
// the same connection:
//   import { Mt5Provider } from 'vela/providers/mt5';
//   chart.data.registerProvider('mt5', new Mt5Provider());
export { Mt5Provider, Mt5Error, DEFAULT_MT5_BRIDGE_URL } from './Mt5Provider';
export type { Mt5ProviderOptions, Mt5Status, Mt5BarRow } from './Mt5Provider';
export { Mt5Trading, orderTypeFor, positionSize, lossPerLot } from './Mt5Trading';
export type { Mt5OrderType, Mt5Account, Mt5Position, Mt5PendingOrder, Mt5SymbolSpec, Mt5Snapshot, Mt5OrderRequest, Mt5TradeResult, SizingMode, SizingInput, SizingResult } from './Mt5Trading';
export type { SymbolDescriptor, ProviderInfo, DataProvider } from '../../../core/ports/DataProvider';
