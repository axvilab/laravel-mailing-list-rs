#![allow(dead_code, unused_macros, unused_imports)]

use laravel::config::database::ConnectionConfig;
use laravel::container::Registrar;
use laravel::foundation::ServiceProvider;
use laravel::testing::prelude::*;
use laravel_mailing_list::{List, MailingListServiceProvider};

/// The application's own Spanish, which `APP_LOCALE=es` chooses.
struct Spanish;

impl ServiceProvider for Spanish {
    fn register(&self, app: &mut Registrar) {
        app.translations(laravel::embed!("tests/lang"));
    }
}

/// A test application with two local lists, `blog` and `news`, its tables migrated, and a home
/// page. `envs` sets environment variables, such as the package's settings.
pub async fn app(connection: ConnectionConfig, envs: &[(&'static str, &'static str)]) -> Application {
    let app = Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_envs(envs.iter().copied())
        .with_config(move |config, _| {
            config.database.default = "app".into();
            config.database.add_connection("app", connection);
        })
        .with_providers(|providers| {
            providers.add(Spanish);
            providers.add(
                MailingListServiceProvider::new()
                    .list("blog", List::local().name("AxVi blog"))
                    .list("news", List::local()),
            );
        })
        .with_routing(|routing, _| {
            routing.web(|route| {
                route.get("/", async || "home");
            });
        })
        .create();
    app.command("migrate").await.assert_successful();
    app
}

/// One test per scenario and database: SQLite in memory, and a fresh database named `$database`
/// on the PostgreSQL and MySQL servers that `MAILING_LIST_TEST_POSTGRES_URL` and
/// `MAILING_LIST_TEST_MYSQL_URL` name. A scenario takes the connection to its database.
macro_rules! on_each_database {
    ($($scenario:ident => $database:literal,)*) => {
        mod sqlite {
            $(
                #[tokio::test]
                async fn $scenario() -> laravel::Result<()> {
                    let mut connection = ConnectionConfig::new("sqlite::memory:");
                    connection.max_connections = 1;
                    super::$scenario(connection).await
                }
            )*
            use laravel::config::database::ConnectionConfig;
        }

        #[cfg(feature = "postgres")]
        mod postgres {
            $(
                #[tokio::test]
                async fn $scenario() -> laravel::Result<()> {
                    let url = std::env::var("MAILING_LIST_TEST_POSTGRES_URL")?;
                    super::$scenario(crate::support::fresh_database(&url, $database).await?).await
                }
            )*
        }

        #[cfg(feature = "mysql")]
        mod mysql {
            $(
                #[tokio::test]
                async fn $scenario() -> laravel::Result<()> {
                    let url = std::env::var("MAILING_LIST_TEST_MYSQL_URL")?;
                    super::$scenario(crate::support::fresh_database(&url, $database).await?).await
                }
            )*
        }
    };
}

/// A connection to a new, empty database named `name` on the server that `url` points at, so each
/// test has a database of its own.
#[cfg(any(feature = "postgres", feature = "mysql"))]
pub async fn fresh_database(url: &str, name: &str) -> laravel::Result<ConnectionConfig> {
    use laravel::config::database::Database;
    use laravel::db::AssertSqlSafe;
    use laravel::db::DatabaseManager;

    let (server, _) = url.rsplit_once('/').expect("the URL names a database");
    let force = if url.starts_with("postgres") {
        " WITH (FORCE)"
    } else {
        ""
    };
    let connection = DatabaseManager::new(&Database::default(), "/tmp").connect(ConnectionConfig::new(url))?;
    for sql in [
        format!("DROP DATABASE IF EXISTS {name}{force}"),
        format!("CREATE DATABASE {name}"),
    ] {
        connection.query(AssertSqlSafe(sql)).statement().await?;
    }
    connection.close().await;
    Ok(ConnectionConfig::new(format!("{server}/{name}")))
}

pub(crate) use on_each_database;

/// A test application on SQLite in memory with a local list, `blog`, and a Mailchimp list,
/// `product`, on the audience `aud123` of an account in the `us21` data center.
#[cfg(feature = "mailchimp")]
pub async fn mailchimp_app(envs: &[(&'static str, &'static str)]) -> Application {
    let mut connection = ConnectionConfig::new("sqlite::memory:");
    connection.max_connections = 1;
    let mut all = vec![("MAILCHIMP_API_KEY", "0123abcd-us21")];
    all.extend_from_slice(envs);
    let app = Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_envs(all)
        .with_config(move |config, _| {
            config.database.default = "app".into();
            config.database.add_connection("app", connection);
        })
        .with_providers(|providers| {
            providers.add(
                MailingListServiceProvider::new()
                    .list("blog", List::local())
                    .list("product", List::mailchimp("aud123").name("Product news")),
            );
        })
        .create();
    app.command("migrate").await.assert_successful();
    app
}

/// A test application on SQLite in memory with laravel-template-engine and a local list, `blog`.
#[cfg(feature = "template-engine")]
pub async fn template_engine_app() -> Application {
    let mut connection = ConnectionConfig::new("sqlite::memory:");
    connection.max_connections = 1;
    let app = Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_config(move |config, _| {
            config.database.default = "app".into();
            config.database.add_connection("app", connection);
        })
        .with_providers(|providers| {
            providers.add(laravel_template_engine::TemplateEngineServiceProvider::new());
            providers.add(
                MailingListServiceProvider::new()
                    .with_template_engine()
                    .list("blog", List::local().name("AxVi blog")),
            );
        })
        .create();
    app.command("migrate").await.assert_successful();
    app
}
