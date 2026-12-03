use agt_core::agent::AgentDriver;
use agt_core::process::Child;
use agt_domain::agents::AgentEvent;

use crate::translate::Translator;

/// Runs until Claude exits. Dropping the consumer's event receiver ends it
/// early, which drops `child` and so kills the process.
pub(crate) async fn drive(child: Child, mut driver: AgentDriver) {
    let Child {
        stdin,
        mut stdout,
        exit,
    } = child;
    let mut stdin = Some(stdin);
    let mut translator = Translator::default();

    loop {
        tokio::select! {
            line = stdout.recv() => {
                let Some(line) = line else { break };
                let reaction = translator.on_line(&line);
                if let Some(stdin) = &stdin {
                    for reply in reaction.replies {
                        let _claude_gone = stdin.send(reply).await;
                    }
                }
                for event in reaction.events {
                    if driver.events.send(event).await.is_err() {
                        return;
                    }
                }
            }
            command = driver.commands.recv(), if stdin.is_some() => {
                match command {
                    Some(command) => {
                        if let (Some(line), Some(stdin)) = (translator.encode(command), &stdin) {
                            let _claude_gone = stdin.send(line).await;
                        }
                    }
                    // Every handle is gone: close stdin so Claude exits after its current turn.
                    None => stdin = None,
                }
            }
        }
    }

    let exit = exit.await.ok();
    let code = exit.as_ref().and_then(|exit| exit.code);
    let error = exit
        .filter(|exit| exit.code != Some(0) && !exit.stderr.is_empty())
        .map(|exit| exit.stderr);
    let _consumer_gone = driver.events.send(AgentEvent::Exited { code, error }).await;
}
