#![allow(clippy::too_many_lines)]
use sea_orm_migration::prelude::*;
use sea_orm_migration::schema::{
    big_integer, big_integer_null, binary, double, integer, integer_null, string, string_null,
    text, text_null,
};

#[derive(DeriveMigrationName)]
pub(super) struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .create_table(
                Table::create()
                    .table(Items::Table)
                    .if_not_exists()
                    .col(string(Items::Id).primary_key())
                    .col(string(Items::Kind))
                    .col(text_null(Items::Title))
                    .col(text_null(Items::Description))
                    .col(text(Items::Body).default(""))
                    .col(string(Items::BodyFormat).default("md"))
                    .col(text(Items::Note).default(""))
                    .col(text_null(Items::SourceUrl))
                    .col(text_null(Items::SourceLabel))
                    .col(text_null(Items::LocalAssetPath))
                    .col(text_null(Items::ThumbnailPath))
                    .col(text(Items::OcrText).default(""))
                    .col(text(Items::Metadata).default("{}"))
                    .col(big_integer(Items::CreatedAt))
                    .col(big_integer(Items::UpdatedAt))
                    .col(integer(Items::Archived).default(0))
                    .col(integer(Items::Favorite).default(0))
                    .to_owned(),
            )
            .await?;

        manager
            .create_index(
                Index::create()
                    .if_not_exists()
                    .name("idx_items_active_updated")
                    .table(Items::Table)
                    .col(Items::Archived)
                    .col((Items::UpdatedAt, IndexOrder::Desc))
                    .col((Items::Id, IndexOrder::Desc))
                    .to_owned(),
            )
            .await?;

        manager
            .create_index(
                Index::create()
                    .if_not_exists()
                    .name("idx_items_kind")
                    .table(Items::Table)
                    .col(Items::Kind)
                    .to_owned(),
            )
            .await?;

        manager
            .create_table(
                Table::create()
                    .table(Jobs::Table)
                    .if_not_exists()
                    .col(string(Jobs::Id).primary_key())
                    .col(string(Jobs::ItemId))
                    .col(string(Jobs::Kind))
                    .col(string(Jobs::Status).default("pending"))
                    .col(integer(Jobs::RetryCount).default(0))
                    .col(integer(Jobs::MaxRetries).default(3))
                    .col(text_null(Jobs::ErrorMessage))
                    .col(big_integer(Jobs::CreatedAt))
                    .col(big_integer_null(Jobs::StartedAt))
                    .col(big_integer_null(Jobs::CompletedAt))
                    .col(string_null(Jobs::WorkerId))
                    .col(big_integer_null(Jobs::LeaseUntil))
                    .col(big_integer(Jobs::ProgressCurrent).default(0))
                    .col(big_integer_null(Jobs::ProgressTotal))
                    .col(text_null(Jobs::ProgressMessage))
                    .foreign_key(
                        ForeignKey::create()
                            .from(Jobs::Table, Jobs::ItemId)
                            .to(Items::Table, Items::Id)
                            .on_delete(ForeignKeyAction::Cascade),
                    )
                    .to_owned(),
            )
            .await?;

        manager
            .create_index(
                Index::create()
                    .if_not_exists()
                    .name("idx_jobs_status_created")
                    .table(Jobs::Table)
                    .col(Jobs::Status)
                    .col(Jobs::CreatedAt)
                    .to_owned(),
            )
            .await?;

        manager
            .create_index(
                Index::create()
                    .if_not_exists()
                    .name("idx_jobs_item")
                    .table(Jobs::Table)
                    .col(Jobs::ItemId)
                    .col((Jobs::CreatedAt, IndexOrder::Desc))
                    .to_owned(),
            )
            .await?;

        manager
            .create_table(
                Table::create()
                    .table(ItemEmbeddings::Table)
                    .if_not_exists()
                    .col(string(ItemEmbeddings::ItemId))
                    .col(string(ItemEmbeddings::Kind))
                    .col(string(ItemEmbeddings::Model))
                    .col(integer(ItemEmbeddings::Dimension))
                    .col(binary(ItemEmbeddings::Vector))
                    .col(big_integer(ItemEmbeddings::CreatedAt))
                    .primary_key(
                        Index::create()
                            .col(ItemEmbeddings::ItemId)
                            .col(ItemEmbeddings::Kind),
                    )
                    .foreign_key(
                        ForeignKey::create()
                            .from(ItemEmbeddings::Table, ItemEmbeddings::ItemId)
                            .to(Items::Table, Items::Id)
                            .on_delete(ForeignKeyAction::Cascade),
                    )
                    .to_owned(),
            )
            .await?;

        manager
            .create_table(
                Table::create()
                    .table(ItemColors::Table)
                    .if_not_exists()
                    .col(string(ItemColors::ItemId))
                    .col(string(ItemColors::Family))
                    .col(double(ItemColors::Coverage))
                    .primary_key(
                        Index::create()
                            .col(ItemColors::ItemId)
                            .col(ItemColors::Family),
                    )
                    .foreign_key(
                        ForeignKey::create()
                            .from(ItemColors::Table, ItemColors::ItemId)
                            .to(Items::Table, Items::Id)
                            .on_delete(ForeignKeyAction::Cascade),
                    )
                    .to_owned(),
            )
            .await?;

        manager
            .create_index(
                Index::create()
                    .if_not_exists()
                    .name("idx_item_colors_family")
                    .table(ItemColors::Table)
                    .col(ItemColors::Family)
                    .col((ItemColors::Coverage, IndexOrder::Desc))
                    .to_owned(),
            )
            .await?;

        manager
            .create_table(
                Table::create()
                    .table(ItemImageFingerprints::Table)
                    .if_not_exists()
                    .col(string(ItemImageFingerprints::ItemId).primary_key())
                    .col(binary(ItemImageFingerprints::Coarse))
                    .col(binary(ItemImageFingerprints::Fingerprint))
                    .foreign_key(
                        ForeignKey::create()
                            .from(ItemImageFingerprints::Table, ItemImageFingerprints::ItemId)
                            .to(Items::Table, Items::Id)
                            .on_delete(ForeignKeyAction::Cascade),
                    )
                    .to_owned(),
            )
            .await?;

        manager
            .create_table(
                Table::create()
                    .table(Spaces::Table)
                    .if_not_exists()
                    .col(string(Spaces::Id).primary_key())
                    .col(string(Spaces::Name))
                    .col(string(Spaces::Color).default("blue"))
                    .col(text(Spaces::Query).default("{}"))
                    .col(string(Spaces::Kind).default("smart"))
                    .col(big_integer(Spaces::Position).default(0))
                    .col(big_integer(Spaces::CreatedAt))
                    .col(big_integer(Spaces::UpdatedAt))
                    .to_owned(),
            )
            .await?;

        manager
            .create_index(
                Index::create()
                    .if_not_exists()
                    .name("idx_spaces_position")
                    .table(Spaces::Table)
                    .col(Spaces::Position)
                    .col(Spaces::CreatedAt)
                    .to_owned(),
            )
            .await?;

        manager
            .create_table(
                Table::create()
                    .table(SpaceItems::Table)
                    .if_not_exists()
                    .col(string(SpaceItems::SpaceId))
                    .col(string(SpaceItems::ItemId))
                    .col(big_integer(SpaceItems::AddedAt))
                    .primary_key(
                        Index::create()
                            .col(SpaceItems::SpaceId)
                            .col(SpaceItems::ItemId),
                    )
                    .to_owned(),
            )
            .await?;

        manager
            .create_table(
                Table::create()
                    .table(SpaceExclusions::Table)
                    .if_not_exists()
                    .col(string(SpaceExclusions::SpaceId))
                    .col(string(SpaceExclusions::ItemId))
                    .col(big_integer(SpaceExclusions::ExcludedAt))
                    .primary_key(
                        Index::create()
                            .col(SpaceExclusions::SpaceId)
                            .col(SpaceExclusions::ItemId),
                    )
                    .to_owned(),
            )
            .await?;

        manager
            .create_table(
                Table::create()
                    .table(AppSettings::Table)
                    .if_not_exists()
                    .col(string(AppSettings::Key).primary_key())
                    .col(text(AppSettings::Value))
                    .to_owned(),
            )
            .await?;

        let _ = integer_null(Jobs::RetryCount);
        Ok(())
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        for tbl in [
            AppSettings::Table.into_table_ref(),
            SpaceExclusions::Table.into_table_ref(),
            SpaceItems::Table.into_table_ref(),
            Spaces::Table.into_table_ref(),
            ItemImageFingerprints::Table.into_table_ref(),
            ItemColors::Table.into_table_ref(),
            ItemEmbeddings::Table.into_table_ref(),
            Jobs::Table.into_table_ref(),
            Items::Table.into_table_ref(),
        ] {
            manager
                .drop_table(Table::drop().table(tbl).if_exists().to_owned())
                .await?;
        }
        Ok(())
    }
}

#[derive(DeriveIden)]
enum Items {
    Table,
    Id,
    Kind,
    Title,
    Description,
    Body,
    BodyFormat,
    Note,
    SourceUrl,
    SourceLabel,
    LocalAssetPath,
    ThumbnailPath,
    OcrText,
    Metadata,
    CreatedAt,
    UpdatedAt,
    Archived,
    Favorite,
}

#[derive(DeriveIden)]
enum Jobs {
    Table,
    Id,
    ItemId,
    Kind,
    Status,
    RetryCount,
    MaxRetries,
    ErrorMessage,
    CreatedAt,
    StartedAt,
    CompletedAt,
    WorkerId,
    LeaseUntil,
    ProgressCurrent,
    ProgressTotal,
    ProgressMessage,
}

#[derive(DeriveIden)]
enum ItemEmbeddings {
    Table,
    ItemId,
    Kind,
    Model,
    Dimension,
    Vector,
    CreatedAt,
}

#[derive(DeriveIden)]
enum ItemColors {
    Table,
    ItemId,
    Family,
    Coverage,
}

#[derive(DeriveIden)]
enum ItemImageFingerprints {
    Table,
    ItemId,
    Coarse,
    Fingerprint,
}

#[derive(DeriveIden)]
enum Spaces {
    Table,
    Id,
    Name,
    Color,
    Query,
    Kind,
    Position,
    CreatedAt,
    UpdatedAt,
}

#[derive(DeriveIden)]
enum SpaceItems {
    Table,
    SpaceId,
    ItemId,
    AddedAt,
}

#[derive(DeriveIden)]
enum SpaceExclusions {
    Table,
    SpaceId,
    ItemId,
    ExcludedAt,
}

#[derive(DeriveIden)]
enum AppSettings {
    Table,
    Key,
    Value,
}
