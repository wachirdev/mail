'use client';

import React, { useEffect, useState } from 'react';
import Link from 'next/link';
import { Card, CardContent, CardHeader, CardFooter } from '@/components/ui/Card';
import { Button } from '@/components/ui/Button';
import { DashboardLayout } from '@/components/dashboard/DashboardLayout';
import { useAuth } from '@/contexts/AuthContext';
import { contacts } from '@/utils/api';
import {
  PlusIcon,
  UsersIcon,
  MagnifyingGlassIcon,
  PencilIcon,
  TrashIcon,
  EnvelopeIcon,
} from '@heroicons/react/24/outline';
import type { Contact, PaginatedResponse } from '@/types';

export default function ContactsPage() {
  const { organization } = useAuth();
  const [contactsData, setContactsData] = useState<PaginatedResponse<Contact>>({
    data: [],
    meta: { page: 1, per_page: 20, total: 0, total_pages: 0 }
  });
  const [isLoading, setIsLoading] = useState(true);
  const [currentPage, setCurrentPage] = useState(1);
  const [searchQuery, setSearchQuery] = useState('');

  useEffect(() => {
    fetchContacts();
  }, [currentPage, searchQuery]);

  const fetchContacts = async () => {
    try {
      setIsLoading(true);

      // For now, use placeholder data since the backend doesn't have contacts yet
      const mockContacts: Contact[] = [
        {
          id: '1',
          email: 'john.doe@example.com',
          first_name: 'John',
          last_name: 'Doe',
          company: 'Acme Corp',
          job_title: 'Marketing Manager',
          custom_fields: { industry: 'Technology', location: 'New York' },
          status: 'active',
          subscribed_at: new Date().toISOString(),
          created_at: new Date().toISOString(),
          updated_at: new Date().toISOString(),
        },
        {
          id: '2',
          email: 'jane.smith@example.com',
          first_name: 'Jane',
          last_name: 'Smith',
          company: 'TechStart Inc',
          job_title: 'CEO',
          custom_fields: { industry: 'SaaS', location: 'San Francisco' },
          status: 'active',
          subscribed_at: new Date().toISOString(),
          created_at: new Date().toISOString(),
          updated_at: new Date().toISOString(),
        },
        {
          id: '3',
          email: 'mike.johnson@example.com',
          first_name: 'Mike',
          last_name: 'Johnson',
          company: 'Design Studio',
          job_title: 'Creative Director',
          custom_fields: { industry: 'Design', location: 'Los Angeles' },
          status: 'active',
          subscribed_at: new Date().toISOString(),
          created_at: new Date().toISOString(),
          updated_at: new Date().toISOString(),
        },
      ];

      const filteredContacts = mockContacts.filter(contact =>
        contact.email.toLowerCase().includes(searchQuery.toLowerCase()) ||
        contact.first_name?.toLowerCase().includes(searchQuery.toLowerCase()) ||
        contact.last_name?.toLowerCase().includes(searchQuery.toLowerCase()) ||
        contact.company?.toLowerCase().includes(searchQuery.toLowerCase())
      );

      setContactsData({
        data: filteredContacts,
        meta: {
          page: currentPage,
          per_page: 20,
          total: filteredContacts.length,
          total_pages: Math.ceil(filteredContacts.length / 20)
        }
      });
    } catch (error) {
      console.error('Failed to fetch contacts:', error);
    } finally {
      setIsLoading(false);
    }
  };

  const getStatusColor = (status: Contact['status']) => {
    switch (status) {
      case 'active':
        return 'bg-green-100 text-green-800';
      case 'unsubscribed':
        return 'bg-red-100 text-red-800';
      case 'bounced':
        return 'bg-orange-100 text-orange-800';
      case 'complained':
        return 'bg-purple-100 text-purple-800';
      default:
        return 'bg-gray-100 text-gray-800';
    }
  };

  if (!organization) {
    return (
      <div className="min-h-screen flex items-center justify-center">
        <div className="text-center">
          <h2 className="text-2xl font-bold text-gray-900 mb-4">Organization Required</h2>
          <p className="text-gray-600">You need to be part of an organization to manage contacts.</p>
        </div>
      </div>
    );
  }

  return (
    <DashboardLayout>
      <div className="space-y-6">
        {/* Header */}
        <div className="flex justify-between items-center">
          <div>
            <h1 className="text-2xl font-bold text-gray-900">Contacts</h1>
            <p className="text-gray-600 mt-1">
              Manage your contact lists and subscriber information
            </p>
          </div>
          <div className="flex space-x-2">
            <Link href="/dashboard/contacts/import">
              <Button variant="outline">
                <EnvelopeIcon className="h-4 w-4 mr-2" />
                Import
              </Button>
            </Link>
            <Link href="/dashboard/contacts/new">
              <Button>
                <PlusIcon className="h-4 w-4 mr-2" />
                Add Contact
              </Button>
            </Link>
          </div>
        </div>

        {/* Stats Cards */}
        <div className="grid grid-cols-1 md:grid-cols-4 gap-6">
          <Card>
            <CardContent className="p-6">
              <div className="flex items-center">
                <UsersIcon className="h-8 w-8 text-blue-600" />
                <div className="ml-4">
                  <p className="text-sm font-medium text-gray-600">Total Contacts</p>
                  <p className="text-2xl font-bold text-gray-900">{contactsData.meta.total}</p>
                </div>
              </div>
            </CardContent>
          </Card>

          <Card>
            <CardContent className="p-6">
              <div className="flex items-center">
                <div className="h-8 w-8 bg-green-600 rounded-full flex items-center justify-center">
                  <span className="text-white text-sm font-bold">
                    {contactsData.data.filter(c => c.status === 'active').length}
                  </span>
                </div>
                <div className="ml-4">
                  <p className="text-sm font-medium text-gray-600">Active</p>
                  <p className="text-2xl font-bold text-gray-900">
                    {((contactsData.data.filter(c => c.status === 'active').length / contactsData.meta.total) * 100).toFixed(1)}%
                  </p>
                </div>
              </div>
            </CardContent>
          </Card>

          <Card>
            <CardContent className="p-6">
              <div className="flex items-center">
                <div className="h-8 w-8 bg-red-600 rounded-full flex items-center justify-center">
                  <span className="text-white text-sm font-bold">
                    {contactsData.data.filter(c => c.status === 'unsubscribed').length}
                  </span>
                </div>
                <div className="ml-4">
                  <p className="text-sm font-medium text-gray-600">Unsubscribed</p>
                  <p className="text-2xl font-bold text-gray-900">
                    {((contactsData.data.filter(c => c.status === 'unsubscribed').length / contactsData.meta.total) * 100).toFixed(1)}%
                  </p>
                </div>
              </div>
            </CardContent>
          </Card>

          <Card>
            <CardContent className="p-6">
              <div className="flex items-center">
                <div className="h-8 w-8 bg-orange-600 rounded-full flex items-center justify-center">
                  <span className="text-white text-sm font-bold">
                    {contactsData.data.filter(c => c.status === 'bounced').length}
                  </span>
                </div>
                <div className="ml-4">
                  <p className="text-sm font-medium text-gray-600">Bounced</p>
                  <p className="text-2xl font-bold text-gray-900">
                    {((contactsData.data.filter(c => c.status === 'bounced').length / contactsData.meta.total) * 100).toFixed(1)}%
                  </p>
                </div>
              </div>
            </CardContent>
          </Card>
        </div>

        {/* Search and Filters */}
        <Card>
          <CardContent className="p-6">
            <div className="flex items-center space-x-4">
              <div className="flex-1">
                <div className="relative">
                  <MagnifyingGlassIcon className="h-5 w-5 absolute left-3 top-1/2 transform -translate-y-1/2 text-gray-400" />
                  <input
                    type="text"
                    placeholder="Search contacts..."
                    value={searchQuery}
                    onChange={(e) => setSearchQuery(e.target.value)}
                    className="w-full pl-10 pr-4 py-2 border border-gray-300 rounded-md focus:ring-blue-500 focus:border-blue-500 sm:text-sm"
                  />
                </div>
              </div>
              <Button variant="outline">
                Filter
              </Button>
            </div>
          </CardContent>
        </Card>

        {/* Contacts List */}
        <Card>
          <CardHeader>
            <h3 className="text-lg font-medium text-gray-900">All Contacts</h3>
          </CardHeader>
          <CardContent>
            {isLoading ? (
              <div className="flex items-center justify-center py-12">
                <div className="animate-spin rounded-full h-8 w-8 border-b-2 border-blue-600"></div>
              </div>
            ) : contactsData.data.length === 0 ? (
              <div className="text-center py-12">
                <UsersIcon className="mx-auto h-12 w-12 text-gray-400" />
                <h3 className="mt-2 text-sm font-medium text-gray-900">No contacts</h3>
                <p className="mt-1 text-sm text-gray-500">
                  {searchQuery ? 'No contacts match your search.' : 'Get started by adding your first contact.'}
                </p>
                {!searchQuery && (
                  <div className="mt-6">
                    <Link href="/dashboard/contacts/new">
                      <Button>
                        <PlusIcon className="h-4 w-4 mr-2" />
                        Add Contact
                      </Button>
                    </Link>
                  </div>
                )}
              </div>
            ) : (
              <div className="space-y-4">
                {contactsData.data.map((contact) => (
                  <div
                    key={contact.id}
                    className="flex items-center justify-between p-4 border border-gray-200 rounded-lg hover:bg-gray-50"
                  >
                    <div className="flex items-center space-x-4">
                      <div className="h-10 w-10 bg-blue-600 rounded-full flex items-center justify-center text-white font-medium">
                        {contact.first_name?.charAt(0) || contact.email.charAt(0).toUpperCase()}
                      </div>
                      <div>
                        <h4 className="text-sm font-medium text-gray-900">
                          {contact.first_name && contact.last_name
                            ? `${contact.first_name} ${contact.last_name}`
                            : contact.email
                          }
                        </h4>
                        <p className="text-sm text-gray-500">{contact.email}</p>
                        {contact.company && (
                          <p className="text-xs text-gray-400">
                            {contact.job_title ? `${contact.job_title} at ` : ''}{contact.company}
                          </p>
                        )}
                        <div className="flex items-center space-x-2 mt-1">
                          <span className={`inline-flex items-center px-2 py-1 rounded-full text-xs font-medium ${getStatusColor(contact.status)}`}>
                            {contact.status}
                          </span>
                          {contact.custom_fields?.industry && (
                            <span className="text-xs text-gray-400">
                              {contact.custom_fields.industry}
                            </span>
                          )}
                        </div>
                      </div>
                    </div>

                    <div className="flex items-center space-x-2">
                      <Link href={`/dashboard/contacts/${contact.id}/edit`}>
                        <Button variant="outline" size="sm">
                          <PencilIcon className="h-4 w-4" />
                        </Button>
                      </Link>
                      <Button variant="outline" size="sm">
                        <TrashIcon className="h-4 w-4" />
                      </Button>
                    </div>
                  </div>
                ))}
              </div>
            )}
          </CardContent>

          {contactsData.meta.total_pages > 1 && (
            <CardFooter>
              <div className="flex items-center justify-between w-full">
                <div className="text-sm text-gray-700">
                  Showing {((currentPage - 1) * 20) + 1} to {Math.min(currentPage * 20, contactsData.meta.total)} of {contactsData.meta.total} contacts
                </div>
                <div className="flex space-x-2">
                  <Button
                    variant="outline"
                    size="sm"
                    disabled={currentPage === 1}
                    onClick={() => setCurrentPage(currentPage - 1)}
                  >
                    Previous
                  </Button>
                  <Button
                    variant="outline"
                    size="sm"
                    disabled={currentPage === contactsData.meta.total_pages}
                    onClick={() => setCurrentPage(currentPage + 1)}
                  >
                    Next
                  </Button>
                </div>
              </div>
            </CardFooter>
          )}
        </Card>
      </div>
    </DashboardLayout>
  );
}
