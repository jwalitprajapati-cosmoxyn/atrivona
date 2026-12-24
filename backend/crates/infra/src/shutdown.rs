use std::future::Future;

pub async fn shutdown_signal(service_name: &'static str) {
    let ctrl_c = async {
        match tokio::signal::ctrl_c().await {
            Ok(()) => Some("ctrl-c"),
            Err(err) => {
                tracing::error!(error = %err, service = service_name, "failed to install ctrl-c handler");
                None
            }
        }
    };

    #[cfg(unix)]
    let terminate = async {
        match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
            Ok(mut signal) => match signal.recv().await {
                Some(()) => Some("SIGTERM"),
                None => {
                    tracing::warn!(service = service_name, "SIGTERM signal stream closed");
                    None
                }
            },
            Err(err) => {
                tracing::error!(error = %err, service = service_name, "failed to install SIGTERM handler");
                None
            }
        }
    };

    #[cfg(not(unix))]
    let terminate = std::future::pending::<Option<&'static str>>();

    let signal_name = await_shutdown_signals(ctrl_c, terminate).await;
    tracing::info!(
        service = service_name,
        signal = signal_name,
        "received shutdown signal"
    );
}

async fn await_shutdown_signals<C, T>(ctrl_c: C, terminate: T) -> &'static str
where
    C: Future<Output = Option<&'static str>>,
    T: Future<Output = Option<&'static str>>,
{
    let ctrl_c = async {
        match ctrl_c.await {
            Some(name) => name,
            None => std::future::pending::<&'static str>().await,
        }
    };
    let terminate = async {
        match terminate.await {
            Some(name) => name,
            None => std::future::pending::<&'static str>().await,
        }
    };

    tokio::select! {
        name = ctrl_c => name,
        name = terminate => name,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[tokio::test]
    async fn await_shutdown_signals_stays_pending_when_both_streams_close_or_error() {
        let ctrl_c = async { None::<&'static str> };
        let terminate = async { None::<&'static str> };
        let result = tokio::time::timeout(
            Duration::from_millis(50),
            await_shutdown_signals(ctrl_c, terminate),
        )
        .await;
        assert!(
            result.is_err(),
            "shutdown should remain pending when signal registration/stream fails"
        );
    }

    #[tokio::test]
    async fn await_shutdown_signals_resolves_when_either_signal_arrives() {
        let from_ctrl_c =
            await_shutdown_signals(async { Some("ctrl-c") }, std::future::pending()).await;
        assert_eq!(from_ctrl_c, "ctrl-c");

        let from_term =
            await_shutdown_signals(std::future::pending(), async { Some("SIGTERM") }).await;
        assert_eq!(from_term, "SIGTERM");
    }
}
