use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("mailing_list_subscribers", |table| {
            table.id();
            table.string("list").length(64);
            table.string("email").length(254);
            table.string("name").nullable();
            table.string("locale").length(16).nullable();
            table.string("status").length(16);
            table.string("consent_source").length(100).nullable();
            table.string("consent_ip").length(45).nullable();
            table.timestamp("requested_at");
            table.timestamp("confirmation_sent_at").nullable();
            table.timestamp("confirmed_at").nullable();
            table.timestamp("unsubscribed_at").nullable();
            table.timestamps();
            table.unique(["list", "email"]);
            table.index(["list", "status"]);
        })
        .await
}
