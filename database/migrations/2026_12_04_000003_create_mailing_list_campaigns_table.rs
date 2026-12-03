use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("mailing_list_campaigns", |table| {
            table.id();
            table.string("list").length(64);
            table.string("subject");
            table.string("format").length(16);
            table.text("body");
            table.text("text").nullable();
            table.string("status").length(16);
            table.timestamp("started_at").nullable();
            table.timestamp("prepared_at").nullable();
            table.timestamp("finished_at").nullable();
            table.timestamps();
            table.index(["list", "status"]);
        })
        .await
}
