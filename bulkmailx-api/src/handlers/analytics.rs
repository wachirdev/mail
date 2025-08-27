use axum::{
    extract::{Path, Query, State},
    http::StatusCode,
    response::Json,
};
use serde::Deserialize;
use uuid::Uuid;
use chrono::{DateTime, Utc, Duration};

use crate::{
    models::ApiResponse,
    routes::AppState,
    middleware::auth::AuthenticatedUser,
};

#[derive(Deserialize)]
pub struct AnalyticsQuery {
    pub start_date: Option<DateTime<Utc>>,
    pub end_date: Option<DateTime<Utc>>,
    pub campaign_id: Option<Uuid>,
}

pub async fn overview_handler(
    State(state): State<AppState>,
    Query(query): Query<AnalyticsQuery>,
    authenticated_user: AuthenticatedUser,
) -> Result<Json<ApiResponse<serde_json::Value>>, StatusCode> {
    let schema_name = state.database
        .get_schema_for_organization(&authenticated_user.organization.id.to_string())
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    let start_date = query.start_date.unwrap_or_else(|| Utc::now() - Duration::days(30));
    let end_date = query.end_date.unwrap_or_else(|| Utc::now());

    // Overall email statistics
    let email_stats: (i64, i64, i64, i64, i64, i64) = state.database
        .fetch_one_in_schema(
            &schema_name,
            r#"
            SELECT
                COUNT(*) as total_sent,
                COUNT(CASE WHEN status = 'delivered' THEN 1 END) as delivered,
                COUNT(CASE WHEN status = 'opened' THEN 1 END) as opened,
                COUNT(CASE WHEN status = 'clicked' THEN 1 END) as clicked,
                COUNT(CASE WHEN status = 'bounced' THEN 1 END) as bounced,
                COUNT(CASE WHEN status = 'complained' THEN 1 END) as complained
            FROM campaign_sends cs
            JOIN campaigns c ON cs.campaign_id = c.id
            WHERE c.created_at >= $1 AND c.created_at <= $2
            "#,
            (start_date, end_date),
        )
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    // Campaign performance
    let campaign_stats: Vec<(String, i32, i32, i32, i32, i32, i32)> = state.database
        .fetch_all_in_schema(
            &schema_name,
            r#"
            SELECT
                c.name,
                COUNT(cs.*) as total_sent,
                COUNT(CASE WHEN cs.status = 'delivered' THEN 1 END) as delivered,
                COUNT(CASE WHEN cs.status = 'opened' THEN 1 END) as opened,
                COUNT(CASE WHEN cs.status = 'clicked' THEN 1 END) as clicked,
                COUNT(CASE WHEN cs.status = 'bounced' THEN 1 END) as bounced,
                COUNT(CASE WHEN cs.status = 'complained' THEN 1 END) as complained
            FROM campaigns c
            LEFT JOIN campaign_sends cs ON c.id = cs.campaign_id
            WHERE c.created_at >= $1 AND c.created_at <= $2
            GROUP BY c.id, c.name
            ORDER BY c.created_at DESC
            LIMIT 10
            "#,
            (start_date, end_date),
        )
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    // Contact engagement over time
    let engagement_trends: Vec<(String, i64, i64, i64)> = state.database
        .fetch_all_in_schema(
            &schema_name,
            r#"
            SELECT
                DATE_TRUNC('day', ae.occurred_at) as date,
                COUNT(CASE WHEN ae.event_type = 'opened' THEN 1 END) as opens,
                COUNT(CASE WHEN ae.event_type = 'clicked' THEN 1 END) as clicks,
                COUNT(CASE WHEN ae.event_type = 'bounced' THEN 1 END) as bounces
            FROM analytics_events ae
            WHERE ae.occurred_at >= $1 AND ae.occurred_at <= $2
            GROUP BY DATE_TRUNC('day', ae.occurred_at)
            ORDER BY date
            "#,
            (start_date, end_date),
        )
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    // Calculate rates
    let (total_sent, delivered, opened, clicked, bounced, complained) = email_stats;
    let delivery_rate = if total_sent > 0 { (delivered as f64 / total_sent as f64) * 100.0 } else { 0.0 };
    let open_rate = if delivered > 0 { (opened as f64 / delivered as f64) * 100.0 } else { 0.0 };
    let click_rate = if opened > 0 { (clicked as f64 / opened as f64) * 100.0 } else { 0.0 };
    let bounce_rate = if total_sent > 0 { (bounced as f64 / total_sent as f64) * 100.0 } else { 0.0 };
    let complaint_rate = if total_sent > 0 { (complained as f64 / total_sent as f64) * 100.0 } else { 0.0 };

    let analytics_data = serde_json::json!({
        "summary": {
            "total_sent": total_sent,
            "delivered": delivered,
            "opened": opened,
            "clicked": clicked,
            "bounced": bounced,
            "complained": complained,
            "delivery_rate": format!("{:.1}%", delivery_rate),
            "open_rate": format!("{:.1}%", open_rate),
            "click_rate": format!("{:.1}%", click_rate),
            "bounce_rate": format!("{:.1}%", bounce_rate),
            "complaint_rate": format!("{:.2}%", complaint_rate)
        },
        "campaign_performance": campaign_stats.into_iter().map(|(name, sent, delivered, opened, clicked, bounced, complained)| {
            let campaign_delivery_rate = if sent > 0 { (delivered as f64 / sent as f64) * 100.0 } else { 0.0 };
            let campaign_open_rate = if delivered > 0 { (opened as f64 / delivered as f64) * 100.0 } else { 0.0 };
            let campaign_click_rate = if opened > 0 { (clicked as f64 / opened as f64) * 100.0 } else { 0.0 };

            serde_json::json!({
                "campaign_name": name,
                "sent": sent,
                "delivered": delivered,
                "opened": opened,
                "clicked": clicked,
                "bounced": bounced,
                "complained": complained,
                "delivery_rate": format!("{:.1}%", campaign_delivery_rate),
                "open_rate": format!("{:.1}%", campaign_open_rate),
                "click_rate": format!("{:.1}%", campaign_click_rate)
            })
        }).collect::<Vec<_>>(),
        "engagement_trends": engagement_trends.into_iter().map(|(date, opens, clicks, bounces)| {
            serde_json::json!({
                "date": date,
                "opens": opens,
                "clicks": clicks,
                "bounces": bounces
            })
        }).collect::<Vec<_>>(),
        "period": {
            "start_date": start_date,
            "end_date": end_date
        }
    });

    Ok(Json(ApiResponse::success(analytics_data)))
}

pub async fn campaign_analytics_handler(
    State(state): State<AppState>,
    Path(campaign_id): Path<String>,
    Query(query): Query<AnalyticsQuery>,
    authenticated_user: AuthenticatedUser,
) -> Result<Json<ApiResponse<serde_json::Value>>, StatusCode> {
    let schema_name = state.database
        .get_schema_for_organization(&authenticated_user.organization.id.to_string())
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    let campaign_uuid = campaign_id.parse::<Uuid>().unwrap();

    // Campaign details
    let campaign: Option<(String, String, i32, i32, i32, i32, i32, i32)> = state.database
        .fetch_one_in_schema(
            &schema_name,
            r#"
            SELECT
                name, subject, total_recipients, sent_count, delivered_count,
                opened_count, clicked_count, bounced_count
            FROM campaigns
            WHERE id = $1
            "#,
            (campaign_uuid,),
        )
        .await
        .ok();

    if campaign.is_none() {
        return Err(StatusCode::NOT_FOUND);
    }

    let (campaign_name, subject, total_recipients, sent_count, delivered_count, opened_count, clicked_count, bounced_count) = campaign.unwrap();

    // Geographic data
    let geographic_data: Vec<(String, i64)> = state.database
        .fetch_all_in_schema(
            &schema_name,
            r#"
            SELECT
                COALESCE(ae.metadata->>'country', 'Unknown') as country,
                COUNT(*) as opens
            FROM analytics_events ae
            WHERE ae.campaign_id = $1 AND ae.event_type = 'opened'
            GROUP BY ae.metadata->>'country'
            ORDER BY opens DESC
            LIMIT 10
            "#,
            (campaign_uuid,),
        )
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    // Device and client data
    let device_data: Vec<(String, i64)> = state.database
        .fetch_all_in_schema(
            &schema_name,
            r#"
            SELECT
                COALESCE(ae.user_agent, 'Unknown') as user_agent,
                COUNT(*) as opens
            FROM analytics_events ae
            WHERE ae.campaign_id = $1 AND ae.event_type = 'opened'
            GROUP BY ae.user_agent
            ORDER BY opens DESC
            LIMIT 10
            "#,
            (campaign_uuid,),
        )
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    // Top links clicked
    let top_links: Vec<(String, i64)> = state.database
        .fetch_all_in_schema(
            &schema_name,
            r#"
            SELECT
                COALESCE(ae.metadata->>'link_url', 'Unknown') as link_url,
                COUNT(*) as clicks
            FROM analytics_events ae
            WHERE ae.campaign_id = $1 AND ae.event_type = 'clicked'
            GROUP BY ae.metadata->>'link_url'
            ORDER BY clicks DESC
            LIMIT 10
            "#,
            (campaign_uuid,),
        )
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    // Hourly engagement
    let hourly_engagement: Vec<(i32, i64, i64)> = state.database
        .fetch_all_in_schema(
            &schema_name,
            r#"
            SELECT
                EXTRACT(hour from ae.occurred_at) as hour,
                COUNT(CASE WHEN ae.event_type = 'opened' THEN 1 END) as opens,
                COUNT(CASE WHEN ae.event_type = 'clicked' THEN 1 END) as clicks
            FROM analytics_events ae
            WHERE ae.campaign_id = $1 AND (ae.event_type = 'opened' OR ae.event_type = 'clicked')
            GROUP BY EXTRACT(hour from ae.occurred_at)
            ORDER BY hour
            "#,
            (campaign_uuid,),
        )
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    let campaign_data = serde_json::json!({
        "campaign": {
            "id": campaign_id,
            "name": campaign_name,
            "subject": subject,
            "total_recipients": total_recipients,
            "sent_count": sent_count,
            "delivered_count": delivered_count,
            "opened_count": opened_count,
            "clicked_count": clicked_count,
            "bounced_count": bounced_count,
            "delivery_rate": if sent_count > 0 { format!("{:.1}%", (delivered_count as f64 / sent_count as f64) * 100.0) } else { "0.0%".to_string() },
            "open_rate": if delivered_count > 0 { format!("{:.1}%", (opened_count as f64 / delivered_count as f64) * 100.0) } else { "0.0%".to_string() },
            "click_rate": if opened_count > 0 { format!("{:.1}%", (clicked_count as f64 / opened_count as f64) * 100.0) } else { "0.0%".to_string() }
        },
        "geographic_data": geographic_data.into_iter().map(|(country, opens)| {
            serde_json::json!({
                "country": country,
                "opens": opens
            })
        }).collect::<Vec<_>>(),
        "device_data": device_data.into_iter().map(|(user_agent, opens)| {
            serde_json::json!({
                "user_agent": user_agent,
                "opens": opens
            })
        }).collect::<Vec<_>>(),
        "top_links": top_links.into_iter().map(|(link_url, clicks)| {
            serde_json::json!({
                "link_url": link_url,
                "clicks": clicks
            })
        }).collect::<Vec<_>>(),
        "hourly_engagement": hourly_engagement.into_iter().map(|(hour, opens, clicks)| {
            serde_json::json!({
                "hour": hour,
                "opens": opens,
                "clicks": clicks
            })
        }).collect::<Vec<_>>()
    });

    Ok(Json(ApiResponse::success(campaign_data)))
}
