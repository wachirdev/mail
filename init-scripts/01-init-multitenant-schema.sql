-- BulkMailX Multi-Tenant Database Initialization
-- This script sets up the foundation for organization-specific schemas

-- Required extensions
CREATE EXTENSION IF NOT EXISTS pgcrypto; -- for gen_random_uuid()
CREATE EXTENSION IF NOT EXISTS "uuid-ossp"; -- optional UUID tools

-- Create the global system schema for cross-organization data
CREATE SCHEMA IF NOT EXISTS system;

-- Global organizations table (system-wide)
CREATE TABLE IF NOT EXISTS system.organizations (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    name VARCHAR(255) NOT NULL,
    domain VARCHAR(255) UNIQUE,
    schema_name VARCHAR(100) UNIQUE,
    logo_url TEXT,
    primary_color VARCHAR(7) DEFAULT '#3B82F6',
    secondary_color VARCHAR(7) DEFAULT '#10B981',
    status VARCHAR(20) DEFAULT 'active' CHECK (status IN ('active', 'suspended', 'pending')),
    plan_type VARCHAR(20) DEFAULT 'free' CHECK (plan_type IN ('free', 'personal_pro', 'personal_max', 'starter', 'professional', 'enterprise', 'corporate', 'custom')),
    email_quota INTEGER DEFAULT 500,
    email_used INTEGER DEFAULT 0,
    created_at TIMESTAMP WITH TIME ZONE DEFAULT NOW(),
    updated_at TIMESTAMP WITH TIME ZONE DEFAULT NOW()
);

-- Global users table (references organizations)
CREATE TABLE IF NOT EXISTS system.users (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    organization_id UUID NOT NULL REFERENCES system.organizations(id) ON DELETE CASCADE,
    email VARCHAR(255) NOT NULL UNIQUE,
    password_hash VARCHAR(255),
    first_name VARCHAR(100),
    last_name VARCHAR(100),
    role VARCHAR(20) DEFAULT 'marketer' CHECK (role IN ('super_admin', 'admin_tier_1', 'organization_admin', 'marketer', 'viewer')),
    status VARCHAR(20) DEFAULT 'active' CHECK (status IN ('active', 'inactive', 'suspended')),
    email_verified BOOLEAN DEFAULT false,
    last_login_at TIMESTAMP WITH TIME ZONE,
    created_at TIMESTAMP WITH TIME ZONE DEFAULT NOW(),
    updated_at TIMESTAMP WITH TIME ZONE DEFAULT NOW()
);

-- Create template schema for organizations
CREATE SCHEMA IF NOT EXISTS template_org;

-- Template users table (per-organization)
CREATE TABLE IF NOT EXISTS template_org.users (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    email VARCHAR(255) NOT NULL UNIQUE,
    password_hash VARCHAR(255),
    first_name VARCHAR(100),
    last_name VARCHAR(100),
    role VARCHAR(20) DEFAULT 'marketer' CHECK (role IN ('organization_admin', 'marketer', 'viewer')),
    status VARCHAR(20) DEFAULT 'active' CHECK (status IN ('active', 'inactive', 'suspended')),
    email_verified BOOLEAN DEFAULT false,
    last_login_at TIMESTAMP WITH TIME ZONE,
    created_at TIMESTAMP WITH TIME ZONE DEFAULT NOW(),
    updated_at TIMESTAMP WITH TIME ZONE DEFAULT NOW()
);

-- Template campaigns table
CREATE TABLE IF NOT EXISTS template_org.campaigns (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    name VARCHAR(255) NOT NULL,
    subject VARCHAR(255) NOT NULL,
    from_name VARCHAR(255) NOT NULL,
    from_email VARCHAR(255) NOT NULL,
    html_content TEXT NOT NULL,
    text_content TEXT,
    status VARCHAR(20) DEFAULT 'draft' CHECK (status IN ('draft', 'scheduled', 'sending', 'sent', 'paused', 'cancelled')),
    scheduled_at TIMESTAMP WITH TIME ZONE,
    sent_at TIMESTAMP WITH TIME ZONE,
    total_recipients INTEGER DEFAULT 0,
    sent_count INTEGER DEFAULT 0,
    delivered_count INTEGER DEFAULT 0,
    opened_count INTEGER DEFAULT 0,
    clicked_count INTEGER DEFAULT 0,
    bounced_count INTEGER DEFAULT 0,
    complained_count INTEGER DEFAULT 0,
    created_by UUID NOT NULL REFERENCES template_org.users(id),
    created_at TIMESTAMP WITH TIME ZONE DEFAULT NOW(),
    updated_at TIMESTAMP WITH TIME ZONE DEFAULT NOW()
);

-- Template templates table
CREATE TABLE IF NOT EXISTS template_org.templates (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    name VARCHAR(255) NOT NULL,
    html_content TEXT NOT NULL,
    text_content TEXT,
    category VARCHAR(50) DEFAULT 'general',
    is_default BOOLEAN DEFAULT false,
    is_locked BOOLEAN DEFAULT false,
    created_by UUID NOT NULL REFERENCES template_org.users(id),
    created_at TIMESTAMP WITH TIME ZONE DEFAULT NOW(),
    updated_at TIMESTAMP WITH TIME ZONE DEFAULT NOW()
);

-- Template contact_lists table
CREATE TABLE IF NOT EXISTS template_org.contact_lists (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    name VARCHAR(255) NOT NULL,
    description TEXT,
    total_contacts INTEGER DEFAULT 0,
    created_by UUID NOT NULL REFERENCES template_org.users(id),
    created_at TIMESTAMP WITH TIME ZONE DEFAULT NOW(),
    updated_at TIMESTAMP WITH TIME ZONE DEFAULT NOW()
);

-- Template contacts table
CREATE TABLE IF NOT EXISTS template_org.contacts (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    email VARCHAR(255) NOT NULL,
    first_name VARCHAR(100),
    last_name VARCHAR(100),
    company VARCHAR(255),
    job_title VARCHAR(100),
    tags TEXT[], -- Array of tags for segmentation
    custom_fields JSONB, -- Flexible custom fields
    status VARCHAR(20) DEFAULT 'active' CHECK (status IN ('active', 'unsubscribed', 'bounced', 'complained')),
    subscribed_at TIMESTAMP WITH TIME ZONE DEFAULT NOW(),
    unsubscribed_at TIMESTAMP WITH TIME ZONE,
    list_id UUID REFERENCES template_org.contact_lists(id) ON DELETE CASCADE,
    created_at TIMESTAMP WITH TIME ZONE DEFAULT NOW(),
    updated_at TIMESTAMP WITH TIME ZONE DEFAULT NOW(),
    UNIQUE(email, list_id)
);

-- Template campaign_contact_lists table (links campaigns to contact lists)
CREATE TABLE IF NOT EXISTS template_org.campaign_contact_lists (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    campaign_id UUID NOT NULL REFERENCES template_org.campaigns(id) ON DELETE CASCADE,
    contact_list_id UUID NOT NULL REFERENCES template_org.contact_lists(id) ON DELETE CASCADE,
    created_at TIMESTAMP WITH TIME ZONE DEFAULT NOW(),
    UNIQUE(campaign_id, contact_list_id)
);

-- Template campaign_sends table (tracks individual email sends)
CREATE TABLE IF NOT EXISTS template_org.campaign_sends (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    campaign_id UUID NOT NULL REFERENCES template_org.campaigns(id) ON DELETE CASCADE,
    contact_id UUID NOT NULL REFERENCES template_org.contacts(id) ON DELETE CASCADE,
    contact_email VARCHAR(255) NOT NULL,
    status VARCHAR(20) DEFAULT 'pending' CHECK (status IN ('pending', 'sent', 'delivered', 'opened', 'clicked', 'bounced', 'complained')),
    sent_at TIMESTAMP WITH TIME ZONE,
    delivered_at TIMESTAMP WITH TIME ZONE,
    first_opened_at TIMESTAMP WITH TIME ZONE,
    first_clicked_at TIMESTAMP WITH TIME ZONE,
    bounced_at TIMESTAMP WITH TIME ZONE,
    complained_at TIMESTAMP WITH TIME ZONE,
    tracking_pixel_url VARCHAR(500),
    unsubscribe_token VARCHAR(100),
    created_at TIMESTAMP WITH TIME ZONE DEFAULT NOW(),
    updated_at TIMESTAMP WITH TIME ZONE DEFAULT NOW()
);

-- Template analytics_events table
CREATE TABLE IF NOT EXISTS template_org.analytics_events (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    campaign_id UUID REFERENCES template_org.campaigns(id) ON DELETE CASCADE,
    contact_id UUID REFERENCES template_org.contacts(id) ON DELETE CASCADE,
    event_type VARCHAR(50) NOT NULL, -- 'sent', 'delivered', 'opened', 'clicked', 'bounced', 'complained', 'unsubscribed'
    occurred_at TIMESTAMP WITH TIME ZONE DEFAULT NOW(),
    metadata JSONB, -- Additional event data
    ip_address INET,
    user_agent TEXT,
    created_at TIMESTAMP WITH TIME ZONE DEFAULT NOW()
);

-- Template smtp_configs table
CREATE TABLE IF NOT EXISTS template_org.smtp_configs (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    domain VARCHAR(255) NOT NULL UNIQUE,
    dkim_private_key TEXT,
    dkim_public_key TEXT,
    spf_record VARCHAR(500),
    dmarc_record VARCHAR(500),
    is_verified BOOLEAN DEFAULT false,
    verification_token VARCHAR(100),
    created_at TIMESTAMP WITH TIME ZONE DEFAULT NOW(),
    updated_at TIMESTAMP WITH TIME ZONE DEFAULT NOW()
);

-- Create indexes for better performance
CREATE INDEX IF NOT EXISTS idx_template_contacts_email ON template_org.contacts(email);
CREATE INDEX IF NOT EXISTS idx_template_contacts_list_id ON template_org.contacts(list_id);
CREATE INDEX IF NOT EXISTS idx_template_contacts_status ON template_org.contacts(status);
CREATE INDEX IF NOT EXISTS idx_template_campaigns_status ON template_org.campaigns(status);
CREATE INDEX IF NOT EXISTS idx_template_campaigns_created_by ON template_org.campaigns(created_by);
CREATE INDEX IF NOT EXISTS idx_template_campaign_contact_lists_campaign_id ON template_org.campaign_contact_lists(campaign_id);
CREATE INDEX IF NOT EXISTS idx_template_campaign_contact_lists_contact_list_id ON template_org.campaign_contact_lists(contact_list_id);
CREATE INDEX IF NOT EXISTS idx_template_campaign_sends_campaign_id ON template_org.campaign_sends(campaign_id);
CREATE INDEX IF NOT EXISTS idx_template_campaign_sends_status ON template_org.campaign_sends(status);
CREATE INDEX IF NOT EXISTS idx_template_analytics_events_campaign_id ON template_org.analytics_events(campaign_id);
CREATE INDEX IF NOT EXISTS idx_template_analytics_events_event_type ON template_org.analytics_events(event_type);
CREATE INDEX IF NOT EXISTS idx_template_analytics_events_occurred_at ON template_org.analytics_events(occurred_at);

-- Create a function to clone the template schema for new organizations
CREATE OR REPLACE FUNCTION system.clone_template_schema(target_schema_name TEXT)
RETURNS VOID AS $$
DECLARE
    sql_query TEXT;
BEGIN
    -- Clone the template schema to the target schema
    EXECUTE format('CREATE SCHEMA IF NOT EXISTS %I', target_schema_name);

    -- Copy all tables from template_org to target schema
    FOR sql_query IN
        SELECT format('CREATE TABLE %I.%I AS SELECT * FROM template_org.%I WITH NO DATA',
                     target_schema_name, table_name, table_name)
        FROM information_schema.tables
        WHERE table_schema = 'template_org' AND table_type = 'BASE TABLE'
    LOOP
        EXECUTE sql_query;
    END LOOP;

    -- Copy indexes
    FOR sql_query IN
        SELECT format('CREATE INDEX %I ON %I.%I (%s)',
                     indexname, target_schema_name, tablename,
                     string_agg(attname, ', ' ORDER BY attnum))
        FROM pg_indexes
        JOIN pg_attribute ON pg_indexes.tablename = pg_attribute.attrelid::regclass::text
        WHERE schemaname = 'template_org' AND attnum > 0
        GROUP BY schemaname, tablename, indexname
    LOOP
        EXECUTE sql_query;
    END LOOP;

    -- Copy foreign key constraints
    FOR sql_query IN
        SELECT format('ALTER TABLE %I.%I ADD CONSTRAINT %I %s',
                     target_schema_name, table_name, constraint_name, pg_get_constraintdef(oid))
        FROM pg_constraint
        JOIN pg_class ON conrelid = oid
        JOIN information_schema.tables ON tables.table_name = pg_class.relname::text
        WHERE tables.table_schema = 'template_org' AND contype = 'f'
    LOOP
        EXECUTE sql_query;
    END LOOP;
END;
$$ LANGUAGE plpgsql;

-- Create a function to create a new organization with its own schema
CREATE OR REPLACE FUNCTION system.create_organization(
    org_name TEXT,
    org_domain TEXT,
    admin_email TEXT,
    admin_first_name TEXT DEFAULT NULL,
    admin_last_name TEXT DEFAULT NULL
)
RETURNS UUID AS $$
DECLARE
    org_id UUID;
    schema_name TEXT;
BEGIN
    -- Generate schema name from domain (remove special chars and limit length)
    schema_name := regexp_replace(lower(org_domain), '[^a-z0-9]', '_', 'g');
    schema_name := 'org_' || schema_name;

    -- Check if schema name already exists
    IF EXISTS (SELECT 1 FROM information_schema.schemata WHERE schema_name = schema_name) THEN
        RAISE EXCEPTION 'Schema name % already exists', schema_name;
    END IF;

    -- Create the organization record
    INSERT INTO system.organizations (name, domain, schema_name)
    VALUES (org_name, org_domain, schema_name)
    RETURNING id INTO org_id;

    -- Clone the template schema
    PERFORM system.clone_template_schema(schema_name);

    -- Create the initial admin user in the organization schema
    EXECUTE format('INSERT INTO %I.users (email, first_name, last_name, role) VALUES ($1, $2, $3, $4)',
                   schema_name)
    USING admin_email, admin_first_name, admin_last_name, 'organization_admin';

    RETURN org_id;
END;
$$ LANGUAGE plpgsql;

-- Insert a default organization for testing
INSERT INTO system.organizations (id, name, domain, schema_name, plan_type, email_quota)
VALUES ('550e8400-e29b-41d4-a716-446655440000', 'Demo Organization', 'demo.bulkmailx.com', 'org_demo', 'starter', 25000);

-- Create the demo organization schema
SELECT system.clone_template_schema('org_demo');

-- Create a demo admin user
INSERT INTO system.users (id, organization_id, email, first_name, last_name, role, email_verified)
VALUES ('660e8400-e29b-41d4-a716-446655440001', '550e8400-e29b-41d4-a716-446655440000', 'admin@demo.bulkmailx.com', 'Demo', 'Admin', 'organization_admin', true);

-- Create corresponding user in the org_demo schema
INSERT INTO org_demo.users (id, email, first_name, last_name, role, email_verified)
VALUES ('660e8400-e29b-41d4-a716-446655440001', 'admin@demo.bulkmailx.com', 'Demo', 'Admin', 'organization_admin', true);

-- Create a demo SMTP config
INSERT INTO org_demo.smtp_configs (domain, is_verified)
VALUES ('demo.bulkmailx.com', true);

COMMIT;
