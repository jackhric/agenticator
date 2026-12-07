import type { Methods } from './generated/index.ts';

export type * from './generated/index.ts';

export type MethodName = keyof Methods;
export type ParamsOf<M extends MethodName> = Methods[M]['params'];
export type ResultOf<M extends MethodName> = Methods[M]['result'];

export { eventMethod, protocolVersion } from './generated/constants.ts';
export { RpcClient, RpcFailure, type Transport } from './client.ts';
