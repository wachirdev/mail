'use client';

import React, { useEffect, useState } from 'react';
import { Card, CardContent, CardHeader, CardFooter } from '@/components/ui/Card';
import { Button } from '@/components/ui/Button';
import { DashboardLayout } from '@/components/dashboard/DashboardLayout';
import { useAuth } from '@/contexts/AuthContext';
import { useBranding } from '@/contexts/BrandingContext';
import { config } from '@/utils/config';
import {
  EnvelopeIcon,
  UsersIcon,
  ChartBarIcon,
  DocumentIcon,
  ArrowUpIcon,
  ArrowDownIcon,
} from '@heroicons/react/24/outline';

interface DashboardStats {
  totalCampaigns: number;
  totalContacts: number;
  totalSent: number;
  openRate: number;
  clickRate: number;
  bounceRate: number;
}

export default function DashboardPage() {
  const { user, organization } = useAuth();
  const { branding } = useBranding();
  const [stats, setStats] = useState<DashboardStats>({
    totalCampaigns: 0,
    totalContacts: 0,
    totalSent: 0,
    openRate: 0,
    clickRate: 0,
    bounceRate: 0,
  });
  const [isLoading, setIsLoading] = useState(true);

  useEffect(() => {
    const fetchStats = async () => {
      try {
        // Fetch campaign stats from API using the utility
        const campaignResponse = await fetch(`${config.apiBaseUrl}/campaigns?page=1&per_page=1`, {
          headers: {
            'Authorization': `Bearer ${localStorage.getItem('auth_token')}`,
            'Content-Type': 'application/json',
          },
        });

        if (campaignResponse.ok) {
          const campaignData = await campaignResponse.json();
          const totalCampaigns = campaignData.data?.pagination?.total || 0;

          // Fetch contacts count
          const contactsResponse = await fetch(`${config.apiBaseUrl}/contacts?page=1&per_page=1`, {
            headers: {
              'Authorization': `Bearer ${localStorage.getItem('auth_token')}`,
              'Content-Type': 'application/json',
            },
          });

          let totalContacts = 0;
          if (contactsResponse.ok) {
            const contactsData = await contactsResponse.json();
            totalContacts = contactsData.data?.pagination?.total || 0;
          }

          // For now, calculate basic stats from available data
          setStats({
            totalCampaigns,
            totalContacts,
            totalSent: 0, // TODO: Calculate from campaign data when analytics API is ready
            openRate: 0, // TODO: Fetch from analytics API
            clickRate: 0, // TODO: Fetch from analytics API
            bounceRate: 0, // TODO: Fetch from analytics API
          });
        } else {
          console.error('Failed to fetch campaign stats');
          // Set default values if API fails
          setStats({
            totalCampaigns: 0,
            totalContacts: 0,
            totalSent: 0,
            openRate: 0,
            clickRate: 0,
            bounceRate: 0,
          });
        }
      } catch (error) {
        console.error('Failed to fetch dashboard stats:', error);
        setStats({
          totalCampaigns: 0,
          totalContacts: 0,
          totalSent: 0,
          openRate: 0,
          clickRate: 0,
          bounceRate: 0,
        });
      } finally {
        setIsLoading(false);
      }
    };

    if (organization) {
      fetchStats();
    }
  }, [organization]);

  if (!organization) {
    return (
      <div className="min-h-screen flex items-center justify-center">
        <div className="text-center">
          <h2 className="text-2xl font-bold text-gray-900 mb-4">Organization Required</h2>
          <p className="text-gray-600">You need to be part of an organization to access the dashboard.</p>
        </div>
      </div>
    );
  }

  return (
    <DashboardLayout>
      <div className="space-y-6">
        {/* Welcome Header */}
        <div className="bg-white rounded-lg shadow-sm border border-gray-200 p-6">
          <h1 className="text-2xl font-bold text-gray-900">
            Welcome back, {user?.first_name || user?.email}!
          </h1>
          <p className="text-gray-600 mt-1">
            Here's what's happening with your email campaigns at {organization.name}.
          </p>
        </div>

        {/* Stats Grid */}
        <div className="grid grid-cols-1 md:grid-cols-2 lg:grid-cols-3 gap-6">
          <Card>
            <CardHeader className="flex flex-row items-center justify-between space-y-0 pb-2">
              <h3 className="text-sm font-medium text-gray-600">Total Campaigns</h3>
              <EnvelopeIcon className="h-4 w-4 text-gray-400" />
            </CardHeader>
            <CardContent>
              <div className="text-2xl font-bold text-gray-900">
                {isLoading ? '...' : stats.totalCampaigns}
              </div>
              <p className="text-xs text-gray-500">
                <span className="text-green-600 flex items-center">
                  <ArrowUpIcon className="h-3 w-3 mr-1" />
                  +12%
                </span>
                from last month
              </p>
            </CardContent>
          </Card>

          <Card>
            <CardHeader className="flex flex-row items-center justify-between space-y-0 pb-2">
              <h3 className="text-sm font-medium text-gray-600">Total Contacts</h3>
              <UsersIcon className="h-4 w-4 text-gray-400" />
            </CardHeader>
            <CardContent>
              <div className="text-2xl font-bold text-gray-900">
                {isLoading ? '...' : stats.totalContacts.toLocaleString()}
              </div>
              <p className="text-xs text-gray-500">
                <span className="text-green-600 flex items-center">
                  <ArrowUpIcon className="h-3 w-3 mr-1" />
                  +8%
                </span>
                from last month
              </p>
            </CardContent>
          </Card>

          <Card>
            <CardHeader className="flex flex-row items-center justify-between space-y-0 pb-2">
              <h3 className="text-sm font-medium text-gray-600">Emails Sent</h3>
              <ChartBarIcon className="h-4 w-4 text-gray-400" />
            </CardHeader>
            <CardContent>
              <div className="text-2xl font-bold text-gray-900">
                {isLoading ? '...' : stats.totalSent.toLocaleString()}
              </div>
              <p className="text-xs text-gray-500">
                <span className="text-red-600 flex items-center">
                  <ArrowDownIcon className="h-3 w-3 mr-1" />
                  -2%
                </span>
                from last month
              </p>
            </CardContent>
          </Card>
        </div>

        {/* Performance Metrics */}
        <div className="grid grid-cols-1 lg:grid-cols-3 gap-6">
          <Card>
            <CardHeader>
              <h3 className="text-lg font-medium text-gray-900">Open Rate</h3>
            </CardHeader>
            <CardContent>
              <div className="text-3xl font-bold text-blue-600">
                {isLoading ? '...' : `${stats.openRate}%`}
              </div>
              <div className="w-full bg-gray-200 rounded-full h-2 mt-3">
                <div
                  className="bg-blue-600 h-2 rounded-full transition-all duration-300"
                  style={{
                    width: `${stats.openRate}%`,
                    backgroundColor: branding.primaryColor
                  }}
                />
              </div>
            </CardContent>
          </Card>

          <Card>
            <CardHeader>
              <h3 className="text-lg font-medium text-gray-900">Click Rate</h3>
            </CardHeader>
            <CardContent>
              <div className="text-3xl font-bold text-green-600">
                {isLoading ? '...' : `${stats.clickRate}%`}
              </div>
              <div className="w-full bg-gray-200 rounded-full h-2 mt-3">
                <div
                  className="bg-green-600 h-2 rounded-full transition-all duration-300"
                  style={{ width: `${stats.clickRate * 10}%` }}
                />
              </div>
            </CardContent>
          </Card>

          <Card>
            <CardHeader>
              <h3 className="text-lg font-medium text-gray-900">Bounce Rate</h3>
            </CardHeader>
            <CardContent>
              <div className="text-3xl font-bold text-red-600">
                {isLoading ? '...' : `${stats.bounceRate}%`}
              </div>
              <div className="w-full bg-gray-200 rounded-full h-2 mt-3">
                <div
                  className="bg-red-600 h-2 rounded-full transition-all duration-300"
                  style={{ width: `${stats.bounceRate * 10}%` }}
                />
              </div>
            </CardContent>
          </Card>
        </div>

        {/* Quick Actions */}
        <Card>
          <CardHeader>
            <h3 className="text-lg font-medium text-gray-900">Quick Actions</h3>
          </CardHeader>
          <CardContent>
            <div className="grid grid-cols-1 sm:grid-cols-2 lg:grid-cols-4 gap-4">
              <Button
                variant="primary"
                className="w-full"
                style={{ backgroundColor: branding.primaryColor }}
              >
                <EnvelopeIcon className="h-4 w-4 mr-2" />
                New Campaign
              </Button>

              <Button variant="outline" className="w-full">
                <UsersIcon className="h-4 w-4 mr-2" />
                Import Contacts
              </Button>

              <Button variant="outline" className="w-full">
                <DocumentIcon className="h-4 w-4 mr-2" />
                Create Template
              </Button>

              <Button variant="outline" className="w-full">
                <ChartBarIcon className="h-4 w-4 mr-2" />
                View Analytics
              </Button>
            </div>
          </CardContent>
        </Card>
      </div>
    </DashboardLayout>
  );
}
