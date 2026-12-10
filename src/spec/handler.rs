//! Reads a handler's argument and return types so the spec matches its signature.

use std::future::Future;

use super::{OperationCtx, OperationInput, OperationOutput};

/// Implemented for every async fn whose arguments and return type are describable.
pub trait OperationHandler<I, O> {
    fn describe(ctx: &mut OperationCtx<'_>);
}

macro_rules! impl_operation_handler {
    ($($arg:ident),*) => {
        impl<F, Fut, Res, $($arg,)*> OperationHandler<($($arg,)*), Res> for F
        where
            F: FnOnce($($arg),*) -> Fut,
            Fut: Future<Output = Res>,
            Res: OperationOutput,
            $($arg: OperationInput,)*
        {
            fn describe(ctx: &mut OperationCtx<'_>) {
                $(<$arg as OperationInput>::describe(ctx);)*
                <Res as OperationOutput>::describe(ctx);
            }
        }
    };
}

impl_operation_handler!();
impl_operation_handler!(T1);
impl_operation_handler!(T1, T2);
impl_operation_handler!(T1, T2, T3);
impl_operation_handler!(T1, T2, T3, T4);
impl_operation_handler!(T1, T2, T3, T4, T5);
impl_operation_handler!(T1, T2, T3, T4, T5, T6);
impl_operation_handler!(T1, T2, T3, T4, T5, T6, T7);
impl_operation_handler!(T1, T2, T3, T4, T5, T6, T7, T8);
