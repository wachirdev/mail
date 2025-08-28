'use client';

import React, { useEffect, useState } from 'react';
import { Card, CardContent, CardHeader } from '@/components/ui/Card';
import { DashboardLayout } from '@/components/dashboard/DashboardLayout';
import { useAuth } from '@/contexts/AuthContext';
import { analytics } from '@/utils/api';
import { config } from '@/utils/config';
import {
  ChartBarIcon,
  EnvelopeIcon,
  UsersIcon,
  EyeIcon,
  CursorArrowRaysIcon,
  ArrowUpIcon,
  ArrowDownIcon,
} from '@heroicons/react/24/outline';

interface AnalyticsData {
  overview: {
    total_sent: number;
    total_delivered: number;
    total_opened: number;
    total_clicked: number;
    total_bounced: number;
    total_unsubscribed: number;
    open_rate: number;
    click_rate: number;
    bounce_rate: number;
    unsubscribe_rate: number;
  };
  campaigns: Array<{
    id: string;
    name: string;
    sent_count: number;
    delivered_count: number;
    opened_count: number;
    clicked_count: number;
    bounced_count: number;
    open_rate: number;
    click_rate: number;
  }>;
  timeline: Array<{
    date: string;
    sent: number;
    opened: number;
    clicked: number;
  }>;
}

export default function AnalyticsPage() {
  const { organization } = useAuth();
  const [analyticsData, setAnalyticsData] = useState<AnalyticsData | null>(null);
  const [isLoading, setIsLoading] = useState(true);

  useEffect(() => {
    fetchAnalytics();
  }, []);

  const fetchAnalytics = async () => {
    try {
      setIsLoading(true);

      // Fetch analytics overview
      const overviewResponse = await fetch(`${config.apiBaseUrl}/analytics/overview?start_date=${new Date(Date.now() - 30 * 24 * 60 * 60 * 1000).toISOString()}&end_date=${new Date().toISOString()}`, {
        headers: {
          'Authorization': `Bearer ${localStorage.getItem('auth_token')}`,
          'Content-Type': 'application/json',
        },
      });

      if (overviewResponse.ok) {
        const overviewResult = await overviewResponse.json();
        const overviewData = overviewResult.data?.summary || {};

        // Fetch campaign performance data
        const campaignsResponse = await fetch(`${config.apiBaseUrl}/campaigns?status=sent&page=1&per_page=10`, {
          headers: {
            'Authorization': `Bearer ${localStorage.getItem('auth_token')}`,
            'Content-Type': 'application/json',
          },
        });

        let campaigns = [];
        if (campaignsResponse.ok) {
          const campaignsResult = await campaignsResponse.json();
          campaigns = (campaignsResult.data?.campaigns || []).map((campaign: any) => ({
            id: campaign.id,
            name: campaign.subject || campaign.name,
            sent_count: campaign.total_recipients,
            delivered_count: campaign.delivered_count,
            opened_count: campaign.opened_count,
            clicked_count: campaign.clicked_count,
            bounced_count: campaign.bounced_count,
            open_rate: campaign.total_recipients > 0 ? (campaign.opened_count / campaign.total_recipients) * 100 : 0,
            click_rate: campaign.opened_count > 0 ? (campaign.clicked_count / campaign.opened_count) * 100 : 0,
          }));
        }

        // Fetch timeline data
        const timelineData = overviewResult.data?.engagement_trends || [];

        setAnalyticsData({
          overview: {
            total_sent: overviewData.total_sent || 0,
            total_delivered: overviewData.delivered || 0,
            total_opened: overviewData.opened || 0,
            total_clicked: overviewData.clicked || 0,
            total_bounced: overviewData.bounced || 0,
            total_unsubscribed: 0, // TODO: Add unsubscribe tracking
            open_rate: parseFloat((overviewData.open_rate || "0%").replace('%', '')),
            click_rate: parseFloat((overviewData.click_rate || "0%").replace('%', '')),
            bounce_rate: parseFloat((overviewData.bounce_rate || "0%").replace('%', '')),
            unsubscribe_rate: 0,
          },
          campaigns,
          timeline: timelineData.map((item: any) => ({
            date: item.date,
            sent: item.sent || 0,
            opened: item.opens || 0,
            clicked: item.clicks || 0,
          })),
        });
      } else {
        // Set default empty data if API fails
        setAnalyticsData({
          overview: {
            total_sent: 0,
            total_delivered: 0,
            total_opened: 0,
            total_clicked: 0,
            total_bounced: 0,
            total_unsubscribed: 0,
            open_rate: 0,
            click_rate: 0,
            bounce_rate: 0,
            unsubscribe_rate: 0,
          },
          campaigns: [],
          timeline: [],
        });
      }
    } catch (error) {
      console.error('Failed to fetch analytics:', error);
      setAnalyticsData(null);
    } finally {
      setIsLoading(false);
    }
  };

  if (!organization) {
    return (
      <div className="min-h-screen flex items-center justify-center">
        <div className="text-center">
          <h2 className="text-2xl font-bold text-gray-900 mb-4">Organization Required</h2>
          <p className="text-gray-600">You need to be part of an organization to view analytics.</p>
        </div>
      </div>
    );
  }

  if (isLoading) {
    return (
      <DashboardLayout>
        <div className="flex items-center justify-center py-12">
          <div className="animate-spin rounded-full h-8 w-8 border-b-2 border-blue-600"></div>
        </div>
      </DashboardLayout>
    );
  }

  if (!analyticsData) {
    return (
      <DashboardLayout>
        <div className="text-center py-12">
          <ChartBarIcon className="mx-auto h-12 w-12 text-gray-400" />
          <h3 className="mt-2 text-sm font-medium text-gray-900">No analytics data</h3>
          <p className="mt-1 text-sm text-gray-500">
            Analytics data will appear here once you start sending campaigns.
          </p>
        </div>
      </DashboardLayout>
    );
  }

  const { overview } = analyticsData;

  return (
    <DashboardLayout>
      <div className="space-y-6">
        {/* Header */}
        <div>
          <h1 className="text-2xl font-bold text-gray-900">Email Analytics</h1>
          <p className="text-gray-600 mt-1">
            Track the performance of your email campaigns
          </p>
        </div>

        {/* Overview Stats */}
        <div className="grid grid-cols-1 md:grid-cols-2 lg:grid-cols-4 gap-6">
          <Card>
            <CardHeader className="flex flex-row items-center justify-between space-y-0 pb-2">
              <h3 className="text-sm font-medium text-gray-600">Total Sent</h3>
              <EnvelopeIcon className="h-4 w-4 text-gray-400" />
            </CardHeader>
            <CardContent>
              <div className="text-2xl font-bold text-gray-900">
                {overview.total_sent.toLocaleString()}
              </div>
              <p className="text-xs text-gray-500">
                <span className="text-green-600 flex items-center">
                  <ArrowUpIcon className="h-3 w-3 mr-1" />
                  +12%
                </span>
                vs last month
              </p>
            </CardContent>
          </Card>

          <Card>
            <CardHeader className="flex flex-row items-center justify-between space-y-0 pb-2">
              <h3 className="text-sm font-medium text-gray-600">Open Rate</h3>
              <EyeIcon className="h-4 w-4 text-gray-400" />
            </CardHeader>
            <CardContent>
              <div className="text-2xl font-bold text-gray-900">
                {overview.open_rate}%
              </div>
              <p className="text-xs text-gray-500">
                <span className="text-green-600 flex items-center">
                  <ArrowUpIcon className="h-3 w-3 mr-1" />
                  +2.1%
                </span>
                vs last month
              </p>
            </CardContent>
          </Card>

          <Card>
            <CardHeader className="flex flex-row items-center justify-between space-y-0 pb-2">
              <h3 className="text-sm font-medium text-gray-600">Click Rate</h3>
              <CursorArrowRaysIcon className="h-4 w-4 text-gray-400" />
            </CardHeader>
            <CardContent>
              <div className="text-2xl font-bold text-gray-900">
                {overview.click_rate}%
              </div>
              <p className="text-xs text-gray-500">
                <span className="text-red-600 flex items-center">
                  <ArrowDownIcon className="h-3 w-3 mr-1" />
                  -0.5%
                </span>
                vs last month
              </p>
            </CardContent>
          </Card>

          <Card>
            <CardHeader className="flex flex-row items-center justify-between space-y-0 pb-2">
              <h3 className="text-sm font-medium text-gray-600">Bounce Rate</h3>
              <UsersIcon className="h-4 w-4 text-gray-400" />
            </CardHeader>
            <CardContent>
              <div className="text-2xl font-bold text-gray-900">
                {overview.bounce_rate}%
              </div>
              <p className="text-xs text-gray-500">
                <span className="text-green-600 flex items-center">
                  <ArrowDownIcon className="h-3 w-3 mr-1" />
                  -1.2%
                </span>
                vs last month
              </p>
            </CardContent>
          </Card>
        </div>

        {/* Performance Breakdown */}
        <div className="grid grid-cols-1 lg:grid-cols-2 gap-6">
          <Card>
            <CardHeader>
              <h3 className="text-lg font-medium text-gray-900">Delivery Performance</h3>
            </CardHeader>
            <CardContent>
              <div className="space-y-4">
                <div className="flex items-center justify-between">
                  <span className="text-sm text-gray-600">Delivered</span>
                  <span className="text-sm font-medium text-gray-900">
                    {overview.total_delivered.toLocaleString()} ({((overview.total_delivered / overview.total_sent) * 100).toFixed(1)}%)
                  </span>
                </div>
                <div className="w-full bg-gray-200 rounded-full h-2">
                  <div
                    className="bg-green-600 h-2 rounded-full"
                    style={{ width: `${(overview.total_delivered / overview.total_sent) * 100}%` }}
                  />
                </div>

                <div className="flex items-center justify-between">
                  <span className="text-sm text-gray-600">Opened</span>
                  <span className="text-sm font-medium text-gray-900">
                    {overview.total_opened.toLocaleString()} ({overview.open_rate}%)
                  </span>
                </div>
                <div className="w-full bg-gray-200 rounded-full h-2">
                  <div
                    className="bg-blue-600 h-2 rounded-full"
                    style={{ width: `${overview.open_rate}%` }}
                  />
                </div>

                <div className="flex items-center justify-between">
                  <span className="text-sm text-gray-600">Clicked</span>
                  <span className="text-sm font-medium text-gray-900">
                    {overview.total_clicked.toLocaleString()} ({overview.click_rate}%)
                  </span>
                </div>
                <div className="w-full bg-gray-200 rounded-full h-2">
                  <div
                    className="bg-purple-600 h-2 rounded-full"
                    style={{ width: `${overview.click_rate}%` }}
                  />
                </div>

                <div className="flex items-center justify-between">
                  <span className="text-sm text-gray-600">Bounced</span>
                  <span className="text-sm font-medium text-gray-900">
                    {overview.total_bounced.toLocaleString()} ({overview.bounce_rate}%)
                  </span>
                </div>
                <div className="w-full bg-gray-200 rounded-full h-2">
                  <div
                    className="bg-red-600 h-2 rounded-full"
                    style={{ width: `${overview.bounce_rate}%` }}
                  />
                </div>
              </div>
            </CardContent>
          </Card>

          <Card>
            <CardHeader>
              <h3 className="text-lg font-medium text-gray-900">Top Performing Campaigns</h3>
            </CardHeader>
            <CardContent>
              <div className="space-y-4">
                {analyticsData.campaigns.slice(0, 5).map((campaign) => (
                  <div key={campaign.id} className="flex items-center justify-between">
                    <div>
                      <p className="text-sm font-medium text-gray-900">{campaign.name}</p>
                      <p className="text-xs text-gray-500">
                        {campaign.sent_count.toLocaleString()} sent
                      </p>
                    </div>
                    <div className="text-right">
                      <p className="text-sm font-medium text-gray-900">
                        {campaign.open_rate}% open rate
                      </p>
                      <p className="text-xs text-gray-500">
                        {campaign.click_rate}% click rate
                      </p>
                    </div>
                  </div>
                ))}
              </div>
            </CardContent>
          </Card>
        </div>

        {/* Recent Activity */}
        <Card>
          <CardHeader>
            <h3 className="text-lg font-medium text-gray-900">Recent Activity</h3>
          </CardHeader>
          <CardContent>
            <div className="space-y-4">
              <div className="flex items-center space-x-3">
                <div className="w-2 h-2 bg-green-500 rounded-full"></div>
                <div className="flex-1">
                  <p className="text-sm text-gray-900">Campaign "Welcome Series" completed sending</p>
                  <p className="text-xs text-gray-500">2 hours ago</p>
                </div>
              </div>
              <div className="flex items-center space-x-3">
                <div className="w-2 h-2 bg-blue-500 rounded-full"></div>
                <div className="flex-1">
                  <p className="text-sm text-gray-900">High open rate detected for "Product Update"</p>
                  <p className="text-xs text-gray-500">4 hours ago</p>
                </div>
              </div>
              <div className="flex items-center space-x-3">
                <div className="w-2 h-2 bg-purple-500 rounded-full"></div>
                <div className="flex-1">
                  <p className="text-sm text-gray-900">New subscriber added to "Newsletter" list</p>
                  <p className="text-xs text-gray-500">6 hours ago</p>
                </div>
              </div>
              <div className="flex items-center space-x-3">
                <div className="w-2 h-2 bg-orange-500 rounded-full"></div>
                <div className="flex-1">
                  <p className="text-sm text-gray-900">Template "Welcome Email" was updated</p>
                  <p className="text-xs text-gray-500">1 day ago</p>
                </div>
              </div>
            </div>
          </CardContent>
        </Card>
      </div>
    </DashboardLayout>
  );
}
