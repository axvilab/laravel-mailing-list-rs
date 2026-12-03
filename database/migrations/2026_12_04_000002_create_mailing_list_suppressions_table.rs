use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("mailing_list_suppressions", |table| {
            table.id();
            table.string("email").length(254).unique();
            table.string("reason").length(16);
            table.text("note").nullable();
            table.timestamps();
        })
        .await
}
