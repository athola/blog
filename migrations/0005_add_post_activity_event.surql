-- Announces a post in /notes the first time it is published. The address tells
-- whether that has happened, since it does not change with the title.
DEFINE EVENT OVERWRITE post_activity ON TABLE post
WHEN ($event = "UPDATE" || $event = "CREATE")
    && $after.is_published = true
    && ($before.is_published = false || $before.is_published = NONE)
    -- Without a slug, the post has no address.
    && ($after.slug || string::slug($after.title) != "")
THEN {
    LET $slug = $after.slug || string::slug($after.title);
    LET $post_url = "https://alexthola.com/post/" + $slug;
    LET $clean_summary = string::trim($after.summary);
    LET $summary = IF string::len($clean_summary) > 180 THEN string::trim(string::slice($clean_summary, 0, 180)) + "..." ELSE $clean_summary END;
    LET $summary_segment = IF $summary = "" THEN "" ELSE " - " + $summary END;

    IF array::is_empty(SELECT VALUE id FROM activity WHERE source = $post_url LIMIT 1) {
        CREATE activity CONTENT {
            content: "Published on Alex Thola's blog: " + $after.title + $summary_segment + " (" + $post_url + ")",
            tags: ["new post", "blog"],
            source: $post_url,
            created_at: time::now()
        };
    };
};
