// API Response Types
export interface ApiResponse<T> {
  success: boolean;
  data?: T;
  error?: string;
  message?: string;
}

// User and Organization Types
export interface User {
  id: string;
  email: string;
  first_name?: string;
  last_name?: string;
  role: UserRole;
  status: UserStatus;
  email_verified: boolean;
  last_login_at?: string;
  created_at: string;
  updated_at: string;
}

export interface Organization {
  id: string;
  name: string;
  domain: string;
  status: OrganizationStatus;
  plan_type: PlanType;
  primary_color: string;
  secondary_color: string;
  logo_url?: string;
  created_at: string;
  updated_at: string;
}

export type UserRole =
  | 'super_admin'
  | 'admin_tier_1'
  | 'organization_admin'
  | 'marketer'
  | 'viewer';

export type UserStatus = 'active' | 'inactive' | 'suspended';

export type OrganizationStatus = 'active' | 'inactive' | 'suspended';

export type PlanType = 'starter' | 'professional' | 'enterprise';

// Authentication Types
export interface LoginRequest {
  email: string;
  password: string;
}

export interface CreateUserRequest {
  email: string;
  password: string;
  first_name?: string;
  last_name?: string;
  organization_id?: string;
}

export interface AuthResponse {
  token: string;
  user: User;
  organization: Organization;
  expires_at: string;
}

// Branding Types
export interface BrandingConfig {
  primaryColor: string;
  secondaryColor: string;
  logoUrl?: string;
  brandName: string;
  customCss?: string;
}

// Campaign Types
export interface Campaign {
  id: string;
  name: string;
  subject: string;
  from_name: string;
  from_email: string;
  html_content: string;
  text_content?: string;
  status: CampaignStatus;
  scheduled_at?: string;
  sent_at?: string;
  total_recipients: number;
  sent_count: number;
  delivered_count: number;
  opened_count: number;
  created_at: string;
  updated_at: string;
}

export type CampaignStatus =
  | 'draft'
  | 'scheduled'
  | 'sending'
  | 'sent'
  | 'paused'
  | 'cancelled';

// Contact and List Types
export interface Contact {
  id: string;
  email: string;
  first_name?: string;
  last_name?: string;
  company?: string;
  job_title?: string;
  custom_fields?: Record<string, any>;
  status: ContactStatus;
  subscribed_at?: string;
  unsubscribed_at?: string;
  created_at: string;
  updated_at: string;
}

export type ContactStatus = 'active' | 'unsubscribed' | 'bounced' | 'complained';

export interface ContactList {
  id: string;
  name: string;
  description?: string;
  contact_count: number;
  created_at: string;
  updated_at: string;
}

// Template Types
export interface Template {
  id: string;
  name: string;
  html_content: string;
  text_content?: string;
  category: string;
  is_default: boolean;
  is_locked: boolean;
  created_by: string;
  created_at: string;
  updated_at: string;
}

// Analytics Types
export interface CampaignAnalytics {
  campaign_id: string;
  sent_count: number;
  delivered_count: number;
  opened_count: number;
  clicked_count: number;
  bounced_count: number;
  complained_count: number;
  unsubscribed_count: number;
  open_rate: number;
  click_rate: number;
  bounce_rate: number;
  unsubscribe_rate: number;
}

// Pagination Types
export interface PaginationMeta {
  page: number;
  per_page: number;
  total: number;
  total_pages: number;
}

export interface PaginatedResponse<T> {
  data: T[];
  meta: PaginationMeta;
}
