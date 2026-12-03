use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("mailing_list_deliveries", |table| {
            table.id();
            table.foreign_id("campaign_id").references("mailing_list_campaigns").cascade_on_delete();
            table.foreign_id("subscriber_id").references("mailing_list_subscribers").cascade_on_delete();
            table.string("status").length(16);
            table.integer("attempts").default(0);
            table.text("error").nullable();
            table.timestamp("sent_at").nullable();
            table.timestamps();
            table.unique(["campaign_id", "subscriber_id"]);
            table.index(["campaign_id", "status"]);
        })
        .await
}
